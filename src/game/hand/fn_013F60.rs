use crate::prelude::*;

pub fn tilemap_set_base(cpu: &Cpu) -> Next {
    cpu.sync(0x013F60)?;

    let level = u16::from(read_byte(LEVEL_DATA_INDEX.address));
    let offset_index = u32::from(level * 2);
    let source_offset = read_word(LEVEL_TILE_BYTES_SOURCE_TABLE + offset_index) as i16;
    let buffer = short_address(TILEMAP_TILE_BYTES);
    cpu.d[0].set_long(offset_index);
    cpu.a[0].set_long(LEVEL_TILE_BYTES_SOURCE_TABLE.wrapping_add(source_offset as u32));
    cpu.a[1].set_long(buffer);
    TILEMAP_BASE.write(buffer);
    // X stays from the add.w that doubled the level; the move.l sets the rest.
    cpu.flags_add(level, level);
    cpu.flags_move(buffer);

    cpu.charge(84 + 28 + 84 + 28 + 126 + 56 + 112 + 84);
    cpu.jump(DECOMPRESSOR_RUN, 0x013F7A)
}
