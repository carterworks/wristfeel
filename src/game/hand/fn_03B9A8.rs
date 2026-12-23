use crate::prelude::*;

const BOB_FRAME_MASK: u8 = 0xF;

fn add_to_y(cpu: &Cpu, dy: u16) {
    let y = level_object::Y.read(cpu.a[0].long());
    let new_y = y.wrapping_add(dy);
    level_object::Y.write(cpu.a[0].long(), new_y);
    cpu.flags_add(y, dy);
}

pub fn linked_part_bob_y(cpu: &Cpu) -> Next {
    cpu.sync(0x03B9A8)?;

    if linked_part_layout::PART_INDEX.read(cpu.a[0].long()) == 0 {
        let dy = LINKED_PART_BOB_DY.read();
        cpu.d[0].set_word(dy);
        add_to_y(cpu, dy);
        cpu.charge(84 + 70 + 84 + 112 + 112);
        return cpu.rts();
    }

    let frame = object_slot::FRAME.read(cpu.a[0].long());
    let table_offset = (frame & BOB_FRAME_MASK) * 2;
    let dy = read_word(LINKED_PART_BOB_DY_TABLE + u32::from(table_offset));
    cpu.d[0].set_word(dy);
    add_to_y(cpu, dy);
    LINKED_PART_BOB_DY.write(dy);
    cpu.flags_move(dy);
    cpu.charge(84 + 56 + 84 + 56 + 28 + 98 + 112 + 84 + 112);
    cpu.rts()
}
