use crate::prelude::*;

const CONTACT_KIND_MASK: u8 = 0x0F;

pub fn player_floor_push_tile_dispatch(cpu: &Cpu) -> Next {
    cpu.sync(0x015BA2)?;

    let contact_kind = u16::from(
        read_byte(player_object_layout::CONTACT_TILE_ATTRIBUTES.of(cpu.a[0].long()))
            & CONTACT_KIND_MASK,
    );
    let doubled = contact_kind + contact_kind;
    let entry_offset = doubled + doubled;
    cpu.d[0].set_word(entry_offset);
    cpu.flags_add(doubled, doubled);

    let target = 0x015BB2 + u32::from(entry_offset);
    cpu.charge(84 + 56 + 28 + 28 + 98);
    cpu.jump(target, 0x015BAE)
}
