use crate::prelude::*;

pub fn object_free(cpu: &Cpu) -> Next {
    cpu.sync(0x0053B4)?;

    let object = cpu.a[0].long();
    let free_head = object_list_heads_layout::FREE.of(OBJECT_LIST_HEADS);
    let next = object_slot::NEXT.read(object);
    cpu.d[0].set_word(next);
    cpu.charge(84);
    if next == 0 {
        cpu.charge(70);
    } else {
        cpu.a[6].set_long(sign_extended(next));
        object_slot::PREVIOUS.write(cpu.a[6].long(), object_slot::PREVIOUS.read(object));
        cpu.charge(56 + 28 + 140);
    }
    cpu.a[5].set_long(sign_extended(object_slot::PREVIOUS.read(object)));
    object_slot::NEXT.write(cpu.a[5].long(), object_slot::NEXT.read(object));
    object_slot::NEXT.write(object, read_word(free_head));
    write_word(free_head, object as u16);
    cpu.flags_move(object as u16);
    cpu.charge(84 + 140 + 140 + 84 + 112);
    cpu.rts()
}
