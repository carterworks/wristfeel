use crate::prelude::*;

pub fn object_sprite_map_set(cpu: &Cpu) -> Next {
    cpu.sync(0x04245C)?;

    let object = cpu.a[0].long();
    let entry_offset = u32::from(u16::from(object_slot::MAPPING.read(object)) * 4);
    cpu.d[0].set_long(entry_offset);
    cpu.a[1].advance(entry_offset);

    object_slot::SIZE_B.write(object, read_word(cpu.a[1].long()));
    cpu.a[1].advance(2);
    // Read after the write above: the table may overlap the object, and the original reads the
    // second word last.
    let size_a = read_word(cpu.a[1].long());
    object_slot::SIZE_A.write(object, size_a);

    cpu.flags_move(size_a);
    // X comes from the second add.w d0,d0, which never carries: the byte times 4 stays below 0x400.
    cpu.x.set(false);

    cpu.charge(28 + 84 + 28 + 28 + 56 + 112 + 112 + 112);
    cpu.rts()
}
