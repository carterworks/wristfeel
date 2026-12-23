use crate::prelude::*;

pub fn script_object_mode_step(cpu: &Cpu) -> Next {
    cpu.sync(0x055CA6)?;

    let mode = script_object::MODE.read(cpu.a[0].long());
    if mode == 0 {
        cpu.d[1].set_long(0);
        cpu.flags_move(0u8);
        cpu.charge(28 + 84 + 70 + 112);
        return cpu.rts();
    }

    let doubled = u16::from(mode).wrapping_sub(1).wrapping_mul(2);
    let entry_offset = u32::from(doubled.wrapping_add(doubled));
    cpu.d[1].set_long(entry_offset);
    cpu.flags_add(doubled, doubled);

    let target = 0x055CBA + entry_offset;
    cpu.charge(28 + 84 + 56 + 28 + 28 + 28 + 98);
    cpu.jump(target, 0x055CB4)
}
