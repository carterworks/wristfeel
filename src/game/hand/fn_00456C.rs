use crate::prelude::*;

const HELD_A: u32 = 0x4000;
const HELD_C: u32 = 0x2000;
const HELD_B: u32 = 0x1000;
const PRESSED_A: u32 = 0x40;
const PRESSED_C: u32 = 0x20;
const PRESSED_B: u32 = 0x10;

fn copy_button(cpu: &Cpu, from: u32, to: u32) {
    let pad = cpu.d[1].long();
    if pad & from == 0 {
        cpu.z.set(true);
        cpu.charge(70 + 70);
        return;
    }
    let remapped = cpu.d[6].long();
    cpu.z.set(remapped & to == 0);
    cpu.d[6].set_long(remapped | to);
    cpu.charge(70 + 56 + 70);
}

pub fn pad_remap_a_c_to_b_and_b_to_c(cpu: &Cpu) -> Next {
    cpu.sync(0x00456C)?;

    cpu.charge(70);
    copy_button(cpu, HELD_A, HELD_B);
    copy_button(cpu, HELD_B, HELD_C);
    copy_button(cpu, HELD_C, HELD_B);

    cpu.sync(0x004592)?;

    copy_button(cpu, PRESSED_A, PRESSED_B);
    copy_button(cpu, PRESSED_B, PRESSED_C);
    copy_button(cpu, PRESSED_C, PRESSED_B);
    cpu.charge(112);
    cpu.rts()
}
