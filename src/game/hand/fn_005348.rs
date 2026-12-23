use crate::prelude::*;

const LAST_HEAD: u16 = 7;
const LAST_SLOT: u16 = 0x52;
const SLOT_BYTES: u32 = 0x50;

pub fn level_object_pool_init(cpu: &Cpu) -> Next {
    cpu.sync(0x005348)?;

    cpu.d[0].set_word(0);
    cpu.a[0].set_long(short_address(OBJECT_LIST_HEADS));
    cpu.d[7].set_word(LAST_HEAD);
    cpu.flags_move(LAST_HEAD);
    cpu.charge(56 + 56 + 56);

    loop {
        cpu.sync(0x005354)?;
        write_word(cpu.a[0].long(), 0);
        cpu.a[0].advance(2);
        cpu.flags_move(0u16);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(56 + 70);
    }

    cpu.a[0].set_long(short_address(OBJECT_POOL));
    object_list_heads_layout::FREE.write(OBJECT_LIST_HEADS, cpu.a[0].word());
    cpu.d[7].set_word(LAST_SLOT);
    cpu.flags_move(LAST_SLOT);
    cpu.charge(56 + 84 + 14 + 56 + 84 + 56);

    loop {
        cpu.sync(0x005366)?;
        cpu.a[1].set_long(sign_extended(cpu.a[0].word()));
        cpu.a[0].advance(SLOT_BYTES);
        object_slot::NEXT.write(cpu.a[1].long(), cpu.a[0].word());
        cpu.flags_move(cpu.a[0].word());
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(28 + 84 + 84 + 70);
    }

    object_slot::NEXT.write(cpu.a[1].long(), 0);
    cpu.flags_move(0u16);
    cpu.charge(28 + 84 + 84 + 84 + 14 + 84 + 112);
    cpu.rts()
}
