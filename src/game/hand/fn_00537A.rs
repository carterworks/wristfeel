use crate::prelude::*;

pub fn object_alloc(cpu: &Cpu) -> Next {
    cpu.sync(0x00537A)?;

    let free_slot = object_list_heads_layout::FREE.read(OBJECT_LIST_HEADS);
    cpu.d[0].set_word(free_slot);
    cpu.flags_move(free_slot);
    if free_slot == 0 {
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    let slot = sign_extended(free_slot);
    cpu.a[6].set_long(slot);
    object_list_heads_layout::FREE.write(OBJECT_LIST_HEADS, object_slot::NEXT.read(slot));
    let first = read_word(cpu.a[1].long());
    cpu.d[0].set_word(first);
    object_slot::NEXT.write(slot, first);
    cpu.flags_move(first);
    cpu.charge(84 + 56 + 28 + 140 + 56 + 84);
    if first == 0 {
        cpu.charge(70);
    } else {
        cpu.a[5].set_long(sign_extended(first));
        object_slot::PREVIOUS.write(cpu.a[5].long(), slot as u16);
        cpu.flags_move(slot as u16);
        cpu.charge(56 + 28 + 84);
    }
    cpu.sync(0x005396)?;

    write_word(cpu.a[1].long(), slot as u16);
    // The list head acts as the next link of a pseudo slot that starts object_slot_next bytes
    // before it.
    cpu.a[5].set_long(cpu.a[1].long().wrapping_sub(object_slot::NEXT.offset));
    object_slot::PREVIOUS.write(slot, cpu.a[5].word());
    write_long(slot, 0);
    object_slot::STATE.write(slot, 0);
    object_slot::STATUS.write(slot, 0);
    object_slot::TERRAIN_OFFSET.write(slot, 0);
    let found = !cpu.d[0].word();
    cpu.d[0].set_word(found);
    cpu.flags_move(found);
    cpu.charge(56 + 56 + 84 + 140 + 112 + 112 + 112 + 28 + 112);
    cpu.rts()
}
