use crate::prelude::*;

pub fn scene_view_update(cpu: &Cpu) -> Next {
    cpu.sync(0x01456C)?;

    let scene = u16::from(SCENE_ID.read());
    let doubled = scene + scene;
    let entry_offset = u32::from(doubled + doubled);
    cpu.d[0].set_long(entry_offset);
    cpu.flags_add(doubled, doubled);

    let target = 0x01457A + entry_offset;
    cpu.charge(28 + 84 + 28 + 28 + 98);
    cpu.jump(target, 0x014576)
}
