use crate::prelude::*;

const MAP_COLUMN_SHIFT: u8 = 8;
const MAP_ROW_SHIFT: u8 = 2;
const MAP_ROW_MASK: u16 = 0xFFC0;
const CELL_COLUMN_SHIFT: u8 = 3;
const CELL_COLUMN_MASK: u16 = 0x001E;
const CELL_ROW_MASK: u16 = 0x01E0;
const BLOCK_ROTATE: u32 = 7;
const NO_BLOCK: u32 = 0xFFFF_FFFF;

pub fn tilemap_tile_address(cpu: &Cpu) -> Next {
    cpu.sync(0x006E3A)?;

    let x = cpu.d[1].word();
    let y = cpu.d[2].word();
    let map_column = x >> MAP_COLUMN_SHIFT;
    let map_row = y >> MAP_ROW_SHIFT & MAP_ROW_MASK;
    let map_offset = map_row + map_column;
    cpu.d[3].set_word(map_column);
    cpu.d[4].set_word(map_offset);
    cpu.flags_add(map_row, map_column);
    let block = read_byte(cpu.a[1].long().wrapping_add(u32::from(map_offset)));
    cpu.d[0].set_long(u32::from(block));
    cpu.flags_move(block);
    cpu.charge(28 + 28 + 154 + 70 + 56 + 28 + 28 + 98);
    if block == 0 || block & 0x80 != 0 {
        // lea of an absolute short address sign-extends it, so a1 carries the high byte.
        cpu.a[1].set_long(short_address(EMPTY_LEVEL_BLOCK));
        cpu.d[0].set_long(NO_BLOCK);
        cpu.flags_move(NO_BLOCK);
        if block == 0 {
            cpu.charge(70);
        } else {
            cpu.charge(56 + 70);
        }
        cpu.charge(56 + 28 + 112);
        return cpu.rts();
    }
    cpu.charge(56 + 56);

    cpu.sync(0x006E52)?;
    let index = u16::from(block).wrapping_sub(1);
    let block_offset = index.rotate_right(BLOCK_ROTATE);
    let cell_column = x >> CELL_COLUMN_SHIFT & CELL_COLUMN_MASK;
    let cell_row = y.wrapping_add(y) & CELL_ROW_MASK;
    let partial = block_offset.wrapping_add(cell_column);
    let offset = partial.wrapping_add(cell_row);
    cpu.d[3].set_word(cell_column);
    cpu.d[4].set_word(cell_row);
    cpu.flags_add(partial, cell_row);
    cpu.charge(28 + 140 + 28 + 28 + 84 + 56 + 28 + 28 + 56 + 28 + 84 + 28);
    let mut base = LEVEL_BLOCK_TILES;
    if cpu.d[5].word() != 0 {
        base = PLANE_B_TILE_INDICES.read();
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }
    cpu.a[1].set_long(base.wrapping_add(sign_extended(offset)));
    cpu.d[0].set_long(0);
    cpu.flags_move(0u32);
    cpu.charge(84 + 28 + 112);
    cpu.rts()
}
