use crate::prelude::*;

const COMPONENT_MASK: u16 = 0x000F;
const COMPONENT_MAX: u16 = 0x000E;

pub fn palette_component_brighten_clamped(cpu: &Cpu) -> Next {
    cpu.sync(0x012A58)?;

    let component = cpu.d[1].word() & COMPONENT_MASK;
    let step = cpu.d[6].word();
    let mut brightened = component.wrapping_add(step);
    cpu.charge(56 + 28 + 56 + 112);

    // X survives from the add.w: neither the cmpi.w nor the move.w touches it.
    cpu.x.set(u32::from(component) + u32::from(step) > 0xFFFF);

    if (brightened as i16) <= COMPONENT_MAX as i16 {
        cpu.flags_cmp(brightened, COMPONENT_MAX);
        cpu.charge(70);
    } else {
        brightened = COMPONENT_MAX;
        cpu.flags_move(brightened);
        cpu.charge(56 + 56);
    }

    cpu.d[1].set_word(brightened);
    cpu.rts()
}
