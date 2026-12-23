use crate::prelude::*;

const TILE_KIND_MASK: u16 = 0xFF;

pub fn player_tile_attribute_dispatch(cpu: &Cpu) -> Next {
    cpu.sync(0x01640A)?;

    let tile_kind = cpu.d[5].word() & TILE_KIND_MASK;
    let doubled = tile_kind + tile_kind;
    let entry_offset = doubled + doubled;
    cpu.d[0].set_word(entry_offset);
    cpu.flags_add(doubled, doubled);

    let target = 0x016418 + u32::from(entry_offset);
    cpu.charge(28 + 56 + 28 + 28 + 98);
    cpu.jump(target, 0x016414)
}
