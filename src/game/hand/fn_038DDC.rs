use crate::prelude::*;

const RECORD_SIZE: u16 = 4;

pub fn launched_object_record_address(cpu: &Cpu) -> Next {
    cpu.sync(0x038DDC)?;

    let index = launcher_object::RECORD_INDEX.read(cpu.a[0].long());
    let record_offset = u16::from(index) * RECORD_SIZE;
    // lea of a short address: the register holds it sign-extended.
    let records = short_address(LAUNCHED_OBJECT_RECORDS);

    cpu.a[1].set_long(records.wrapping_add(u32::from(record_offset)));
    cpu.d[0].set_long(u32::from(record_offset));
    cpu.flags_move(record_offset);
    // lsl clears X: an index byte shifted left twice never reaches bit 15.
    cpu.x.set(false);
    cpu.charge(56 + 28 + 84 + 42 + 28 + 56 + 112);
    cpu.rts()
}
