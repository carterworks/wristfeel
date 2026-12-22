use crate::prelude::*;

pub fn tile_attributes_load(cpu: &Cpu) -> Next {
    cpu.sync(0x013F80)?;

    let level = u16::from(read_byte(LEVEL_DATA_INDEX.address));
    let offset_index = u32::from(level * 2);
    let source_offset = read_word(LEVEL_TILE_ATTRIBUTES_SOURCE_TABLE + offset_index) as i16;
    cpu.d[0].set_long(offset_index);
    cpu.a[0].set_long(LEVEL_TILE_ATTRIBUTES_SOURCE_TABLE.wrapping_add(source_offset as u32));
    cpu.a[1].set_long(short_address(TILEMAP_TILE_ATTRIBUTES));
    cpu.flags_add(level, level);

    cpu.charge(84 + 28 + 84 + 28 + 126 + 56 + 84);
    cpu.jump(DECOMPRESSOR_RUN, 0x013F96)
}
