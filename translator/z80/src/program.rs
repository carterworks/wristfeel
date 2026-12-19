//! Whole-program and single-instruction C generation for the Z80
//! (tools/z80/program.py).

use std::collections::BTreeSet;

use crate::analysis::InsnMap;
use crate::decode::Insn;
use crate::emit::{
    Branch, EmitError, EmitResult, Flow, Repeat, cond_expr, emit_instruction, emit_line,
};
use crate::pycompat::hex;

fn charge(lines: &mut Vec<String>, cost: i64, indent: &str) {
    if cost != 0 {
        emit_line(lines, &format!("{indent}z->cycles += {cost};"));
    }
}

/// The whole-driver flow: transfers become `goto`s between the labels of the
/// translated instructions.
struct ProgramFlow {
    labels: BTreeSet<i64>,
}

impl ProgramFlow {
    fn require(&self, target: u16, what: &str) -> EmitResult {
        if self.labels.contains(&(target as i64)) {
            Ok(())
        } else {
            Err(EmitError::new(format!(
                "{what} {target:04X}, which is not a translated instruction"
            )))
        }
    }

    fn taken_branch(lines: &mut Vec<String>, branch: &Branch) {
        if let Some(wz) = branch.wz {
            emit_line(lines, &format!("    z->wz = 0x{wz:04X};"));
        }
        charge(lines, branch.taken, "    ");
        let target = branch.target;
        emit_line(lines, &format!("    z->pc = 0x{target:04X};"));
        emit_line(lines, &format!("    goto L_{target:04X};"));
        emit_line(lines, "}");
    }
}

impl Flow for ProgramFlow {
    fn finish(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        charge(lines, cost, "");
        Ok(())
    }

    fn jump(&mut self, lines: &mut Vec<String>, target: u16, cost: i64) -> EmitResult {
        self.require(target, "jump to")?;
        charge(lines, cost, "");
        emit_line(lines, &format!("z->pc = 0x{target:04X};"));
        emit_line(lines, &format!("goto L_{target:04X};"));
        Ok(())
    }

    fn branch(&mut self, lines: &mut Vec<String>, branch: &Branch) -> EmitResult {
        self.require(branch.target, "branch to")?;
        emit_line(lines, &format!("if ({}) {{", branch.test.c_expr()?));
        Self::taken_branch(lines, branch);
        charge(lines, branch.not_taken, "");
        Ok(())
    }

    fn call(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.require(target, "call to")?;
        emit_line(lines, &format!("z80_push16(z, 0x{ret:04X});"));
        charge(lines, cost, "");
        emit_line(lines, &format!("z->pc = 0x{target:04X};"));
        emit_line(lines, &format!("goto L_{target:04X};"));
        Ok(())
    }

    fn cond_call(&mut self, lines: &mut Vec<String>, branch: &Branch, ret: u16) -> EmitResult {
        self.require(branch.target, "call to")?;
        emit_line(lines, &format!("if ({}) {{", branch.test.c_expr()?));
        emit_line(lines, &format!("    z80_push16(z, 0x{ret:04X});"));
        Self::taken_branch(lines, branch);
        charge(lines, branch.not_taken, "");
        Ok(())
    }

    fn ret(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        emit_line(lines, "z->pc = z80_pop16(z);");
        emit_line(lines, "z->wz = z->pc;");
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn cond_ret(
        &mut self,
        lines: &mut Vec<String>,
        cond: &str,
        taken: i64,
        not_taken: i64,
    ) -> EmitResult {
        emit_line(lines, &format!("if ({}) {{", cond_expr(cond)?));
        emit_line(lines, "    z->pc = z80_pop16(z);");
        emit_line(lines, "    z->wz = z->pc;");
        charge(lines, taken, "    ");
        emit_line(lines, "    return;");
        emit_line(lines, "}");
        charge(lines, not_taken, "");
        Ok(())
    }

    fn rst(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z80_push16(z, 0x{ret:04X});"));
        charge(lines, cost, "");
        emit_line(lines, &format!("z->pc = 0x{target:04X};"));
        if self.labels.contains(&(target as i64)) {
            emit_line(lines, &format!("goto L_{target:04X};"));
        } else {
            emit_line(lines, "return;");
        }
        Ok(())
    }

    fn jump_indirect(&mut self, lines: &mut Vec<String>, expr: &str, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z->pc = {expr};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn halt(&mut self, lines: &mut Vec<String>, next_addr: u16, cost: i64) -> EmitResult {
        emit_line(lines, "z->halted = 1;");
        emit_line(lines, &format!("z->pc = 0x{next_addr:04X};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn repeat(&mut self, lines: &mut Vec<String>, repeat: &Repeat) -> EmitResult {
        let target = repeat.target;
        self.require(target, "repeat to")?;
        charge(lines, repeat.base, "");
        emit_line(lines, &format!("if ({}) {{", repeat.condition));
        if let Some(wz) = repeat.wz {
            emit_line(lines, &format!("    z->wz = 0x{wz:04X};"));
        }
        charge(lines, repeat.extra, "    ");
        emit_line(lines, &format!("    goto L_{target:04X};"));
        emit_line(lines, "}");
        Ok(())
    }
}

/// The one-instruction flow of `--one`: every path sets the program counter
/// and returns.
struct TestFlow {
    next_addr: u16,
}

impl TestFlow {
    fn otherwise(&self, lines: &mut Vec<String>, not_taken: i64) {
        emit_line(lines, "} else {");
        emit_line(lines, &format!("    z->pc = 0x{:04X};", self.next_addr));
        charge(lines, not_taken, "    ");
        emit_line(lines, "}");
        emit_line(lines, "return;");
    }
}

impl Flow for TestFlow {
    fn finish(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z->pc = 0x{:04X};", self.next_addr));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn jump(&mut self, lines: &mut Vec<String>, target: u16, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z->pc = 0x{target:04X};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn branch(&mut self, lines: &mut Vec<String>, branch: &Branch) -> EmitResult {
        emit_line(lines, &format!("if ({}) {{", branch.test.c_expr()?));
        if let Some(wz) = branch.wz {
            emit_line(lines, &format!("    z->wz = 0x{wz:04X};"));
        }
        emit_line(lines, &format!("    z->pc = 0x{:04X};", branch.target));
        charge(lines, branch.taken, "    ");
        self.otherwise(lines, branch.not_taken);
        Ok(())
    }

    fn call(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z80_push16(z, 0x{ret:04X});"));
        emit_line(lines, &format!("z->pc = 0x{target:04X};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn cond_call(&mut self, lines: &mut Vec<String>, branch: &Branch, ret: u16) -> EmitResult {
        emit_line(lines, &format!("if ({}) {{", branch.test.c_expr()?));
        emit_line(lines, &format!("    z80_push16(z, 0x{ret:04X});"));
        emit_line(lines, &format!("    z->pc = 0x{:04X};", branch.target));
        charge(lines, branch.taken, "    ");
        self.otherwise(lines, branch.not_taken);
        Ok(())
    }

    fn ret(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        emit_line(lines, "z->pc = z80_pop16(z);");
        emit_line(lines, "z->wz = z->pc;");
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn cond_ret(
        &mut self,
        lines: &mut Vec<String>,
        cond: &str,
        taken: i64,
        not_taken: i64,
    ) -> EmitResult {
        emit_line(lines, &format!("if ({}) {{", cond_expr(cond)?));
        emit_line(lines, "    z->pc = z80_pop16(z);");
        emit_line(lines, "    z->wz = z->pc;");
        charge(lines, taken, "    ");
        self.otherwise(lines, not_taken);
        Ok(())
    }

    fn rst(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.call(lines, target, ret, cost)
    }

    fn jump_indirect(&mut self, lines: &mut Vec<String>, expr: &str, cost: i64) -> EmitResult {
        emit_line(lines, &format!("z->pc = {expr};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn halt(&mut self, lines: &mut Vec<String>, next_addr: u16, cost: i64) -> EmitResult {
        emit_line(lines, "z->halted = 1;");
        emit_line(lines, &format!("z->pc = 0x{next_addr:04X};"));
        charge(lines, cost, "");
        emit_line(lines, "return;");
        Ok(())
    }

    fn repeat(&mut self, lines: &mut Vec<String>, repeat: &Repeat) -> EmitResult {
        self.finish(lines, repeat.base)
    }
}

/// Collects the cycle costs an instruction hands to its flow.
#[derive(Debug, Default)]
struct CostProbe {
    costs: Vec<i64>,
}

impl Flow for CostProbe {
    fn finish(&mut self, _: &mut Vec<String>, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn jump(&mut self, _: &mut Vec<String>, _: u16, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn branch(&mut self, _: &mut Vec<String>, branch: &Branch) -> EmitResult {
        self.costs.extend([branch.taken, branch.not_taken]);
        Ok(())
    }

    fn call(&mut self, _: &mut Vec<String>, _: u16, _: u16, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn cond_call(&mut self, _: &mut Vec<String>, branch: &Branch, _: u16) -> EmitResult {
        self.costs.extend([branch.taken, branch.not_taken]);
        Ok(())
    }

    fn ret(&mut self, _: &mut Vec<String>, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn cond_ret(&mut self, _: &mut Vec<String>, _: &str, taken: i64, not_taken: i64) -> EmitResult {
        self.costs.extend([taken, not_taken]);
        Ok(())
    }

    fn rst(&mut self, _: &mut Vec<String>, _: u16, _: u16, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn jump_indirect(&mut self, _: &mut Vec<String>, _: &str, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn halt(&mut self, _: &mut Vec<String>, _: u16, cost: i64) -> EmitResult {
        self.costs.push(cost);
        Ok(())
    }

    fn repeat(&mut self, _: &mut Vec<String>, repeat: &Repeat) -> EmitResult {
        self.costs.push(repeat.base);
        Ok(())
    }
}

/// Charges the instruction's cheapest path before its body runs.
///
/// The reference core counts an instruction's T-states before executing it, so
/// its memory and port accesses (and the write times in ym.log) carry the
/// instruction's end time, docs/z80_translator.md "Access timing".  Only the
/// extra cycles of a taken branch or a repeat stay at the end.
struct Precharged<'a> {
    inner: &'a mut dyn Flow,
    base: i64,
}

impl Precharged<'_> {
    fn reduced<'b>(&self, branch: &Branch<'b>) -> Branch<'b> {
        Branch {
            taken: branch.taken - self.base,
            not_taken: branch.not_taken - self.base,
            ..*branch
        }
    }
}

impl Flow for Precharged<'_> {
    fn finish(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        self.inner.finish(lines, cost - self.base)
    }

    fn jump(&mut self, lines: &mut Vec<String>, target: u16, cost: i64) -> EmitResult {
        self.inner.jump(lines, target, cost - self.base)
    }

    fn branch(&mut self, lines: &mut Vec<String>, branch: &Branch) -> EmitResult {
        let reduced = self.reduced(branch);
        self.inner.branch(lines, &reduced)
    }

    fn call(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.inner.call(lines, target, ret, cost - self.base)
    }

    fn cond_call(&mut self, lines: &mut Vec<String>, branch: &Branch, ret: u16) -> EmitResult {
        let reduced = self.reduced(branch);
        self.inner.cond_call(lines, &reduced, ret)
    }

    fn ret(&mut self, lines: &mut Vec<String>, cost: i64) -> EmitResult {
        self.inner.ret(lines, cost - self.base)
    }

    fn cond_ret(
        &mut self,
        lines: &mut Vec<String>,
        cond: &str,
        taken: i64,
        not_taken: i64,
    ) -> EmitResult {
        self.inner
            .cond_ret(lines, cond, taken - self.base, not_taken - self.base)
    }

    fn rst(&mut self, lines: &mut Vec<String>, target: u16, ret: u16, cost: i64) -> EmitResult {
        self.inner.rst(lines, target, ret, cost - self.base)
    }

    fn jump_indirect(&mut self, lines: &mut Vec<String>, expr: &str, cost: i64) -> EmitResult {
        self.inner.jump_indirect(lines, expr, cost - self.base)
    }

    fn halt(&mut self, lines: &mut Vec<String>, next_addr: u16, cost: i64) -> EmitResult {
        self.inner.halt(lines, next_addr, cost - self.base)
    }

    fn repeat(&mut self, lines: &mut Vec<String>, repeat: &Repeat) -> EmitResult {
        let reduced = Repeat {
            base: repeat.base - self.base,
            ..*repeat
        };
        self.inner.repeat(lines, &reduced)
    }
}

fn emit_precharged(
    insn: &Insn,
    flow: &mut dyn Flow,
    mutable: &BTreeSet<i64>,
) -> EmitResult<Vec<String>> {
    let mut probe = CostProbe::default();
    emit_instruction(insn, &mut probe, mutable)?;
    let Some(&base) = probe.costs.iter().min() else {
        return Err(EmitError::new(format!(
            "instruction at {:04X} charges no cycles",
            insn.addr
        )));
    };
    let mut precharged = Precharged { inner: flow, base };
    let mut lines = emit_instruction(insn, &mut precharged, mutable)?;
    lines.insert(1, format!("    z->cycles += {base};"));
    Ok(lines)
}

/// The lines of program.py's whole-driver function `function_name`: a resume
/// switch over every translated address, then each instruction under its
/// label with its cheapest path charged first.
///
/// # Errors
///
/// [`EmitError`] for an instruction that cannot be translated or a transfer to
/// an address that is not translated.
pub fn program_lines(
    insns: &InsnMap,
    mutable: &BTreeSet<i64>,
    function_name: &str,
) -> EmitResult<Vec<String>> {
    let sorted = insns.sorted();
    let labels: BTreeSet<i64> = sorted.iter().map(|(addr, _)| *addr).collect();
    let mut flow = ProgramFlow { labels };
    let mut lines = vec![
        format!("void {function_name}(struct z80 *z)"),
        "{".to_string(),
    ];
    lines.push("  switch (z->pc) {".to_string());
    for (addr, _) in &sorted {
        let label = hex(*addr as i128, 4);
        lines.push(format!("  case 0x{label}: goto L_{label};"));
    }
    lines.push(
        "  default: z80_trap(z, \"resume at untranslated address %04X\", z->pc);".to_string(),
    );
    lines.push("  }".to_string());
    for (addr, insn) in &sorted {
        let label = hex(*addr as i128, 4);
        lines.push(format!("L_{label}: Z80_CHECK(0x{label});"));
        lines.push("  {".to_string());
        lines.extend(emit_precharged(insn, &mut flow, mutable)?);
        lines.push("  }".to_string());
    }
    lines.push("}".to_string());
    Ok(lines)
}

/// The lines of program.py's one-instruction test function `function_name`,
/// whose single label is `at`.
///
/// # Errors
///
/// [`EmitError`] for an instruction that cannot be translated.
pub fn one_lines(
    insn: &Insn,
    mutable: &BTreeSet<i64>,
    function_name: &str,
    at: i64,
) -> EmitResult<Vec<String>> {
    let mut flow = TestFlow {
        next_addr: insn.next_addr(),
    };
    let label = hex(at as i128, 4);
    let mut lines = vec![
        format!("void {function_name}(struct z80 *z)"),
        "{".to_string(),
    ];
    lines.push("  switch (z->pc) {".to_string());
    lines.push(format!("  case 0x{label}: goto L_{label};"));
    lines.push("  default: z80_trap(z, \"one-instruction test at %04X\", z->pc);".to_string());
    lines.push("  }".to_string());
    lines.push(format!("L_{label}:"));
    lines.push("  {".to_string());
    lines.extend(emit_precharged(insn, &mut flow, mutable)?);
    lines.push("  }".to_string());
    lines.push("}".to_string());
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::decode;

    fn insn(bytes: &[u8], at: i64) -> Insn {
        decode(bytes, at, at).unwrap()
    }

    #[test]
    fn one_lines_charges_the_cheaper_path_first() {
        // Arrange
        let jr_nz = insn(&[0x20, 0x05], 0x1000);

        // Act
        let lines = one_lines(&jr_nz, &BTreeSet::new(), "f", 0x1000).unwrap();

        // Assert
        assert_eq!(
            lines.join("\n"),
            "void f(struct z80 *z)\n{\n  switch (z->pc) {\n  case 0x1000: goto L_1000;\n  default: z80_trap(z, \"one-instruction test at %04X\", z->pc);\n  }\nL_1000:\n  {\n    z80_inc_r(z, 1);\n    z->cycles += 7;\n    if (!(z->f & Z80_ZF)) {\n        z->wz = 0x1007;\n        z->pc = 0x1007;\n        z->cycles += 5;\n    } else {\n        z->pc = 0x1002;\n    }\n    return;\n  }\n}"
        );
    }

    #[test]
    fn one_lines_reads_a_mutable_displacement_at_run_time() {
        // Arrange
        let load = insn(&[0xDD, 0x7E, 0x05], 0x1000);
        let mutable = BTreeSet::from([0x1002]);

        // Act
        let lines = one_lines(&load, &mutable, "g", 0x1000).unwrap();

        // Assert
        assert_eq!(
            lines[10],
            "    uint16_t ea0 = (uint16_t)(z->ix + (int8_t)z80_read8(z, 0x1002));"
        );
    }

    #[test]
    fn program_lines_repeats_blocks_and_jumps_between_labels() {
        // Arrange
        let insns: InsnMap = [(0, insn(&[0xED, 0xB0], 0)), (2, insn(&[0xC3, 0, 0], 2))]
            .into_iter()
            .collect();

        // Act
        let lines = program_lines(&insns, &BTreeSet::new(), "run").unwrap();

        // Assert
        assert_eq!(
            lines.join("\n"),
            "void run(struct z80 *z)\n{\n  switch (z->pc) {\n  case 0x0000: goto L_0000;\n  case 0x0002: goto L_0002;\n  default: z80_trap(z, \"resume at untranslated address %04X\", z->pc);\n  }\nL_0000: Z80_CHECK(0x0000);\n  {\n    z80_inc_r(z, 2);\n    z->cycles += 16;\n    uint16_t hl0 = z80_get_hl(z);\n    uint16_t de1 = z80_get_de(z);\n    uint8_t v2 = z80_read8(z, hl0);\n    z80_write8(z, de1, v2);\n    z80_set_hl(z, (uint16_t)(hl0 + 1));\n    z80_set_de(z, (uint16_t)(de1 + 1));\n    z80_set_bc(z, (uint16_t)(z80_get_bc(z) - 1));\n    z80_ldi_flags(z, v2, z80_get_bc(z));\n    if (z80_get_bc(z) != 0) {\n        z->wz = 0x0001;\n        z->cycles += 5;\n        goto L_0000;\n    }\n  }\nL_0002: Z80_CHECK(0x0002);\n  {\n    z80_inc_r(z, 1);\n    z->cycles += 10;\n    z->wz = 0x0000;\n    z->pc = 0x0000;\n    goto L_0000;\n  }\n}"
        );
    }

    #[test]
    fn program_lines_pushes_the_return_of_a_conditional_call() {
        // Arrange
        let insns: InsnMap = [(0, insn(&[0xC4, 0, 0], 0)), (3, insn(&[0x76], 3))]
            .into_iter()
            .collect();

        // Act
        let lines = program_lines(&insns, &BTreeSet::new(), "run").unwrap();

        // Assert
        assert_eq!(
            lines[9..19].join("\n"),
            "    z80_inc_r(z, 1);\n    z->cycles += 10;\n    z->wz = 0x0000;\n    if (!(z->f & Z80_ZF)) {\n        z80_push16(z, 0x0003);\n        z->cycles += 7;\n        z->pc = 0x0000;\n        goto L_0000;\n    }\n  }"
        );
    }

    #[test]
    fn program_lines_refuses_a_jump_out_of_the_program() {
        // Arrange
        let insns: InsnMap = [(0, insn(&[0xC3, 0x34, 0x12], 0))].into_iter().collect();

        // Act
        let error = program_lines(&insns, &BTreeSet::new(), "run").unwrap_err();

        // Assert
        assert_eq!(
            error.message(),
            "jump to 1234, which is not a translated instruction"
        );
    }

    #[test]
    fn cost_probe_and_precharged_split_the_costs() {
        // Arrange
        let mut probe = CostProbe::default();
        let branch = Branch {
            test: crate::emit::Test::Condition("z"),
            target: 0,
            taken: 12,
            not_taken: 7,
            wz: None,
        };
        let mut lines = Vec::new();

        // Act
        probe.branch(&mut lines, &branch).unwrap();
        let mut precharged = Precharged {
            inner: &mut probe,
            base: 7,
        };
        precharged.branch(&mut lines, &branch).unwrap();

        // Assert
        assert_eq!(probe.costs, [12, 7, 5, 0]);
        assert!(lines.is_empty());
    }
}
