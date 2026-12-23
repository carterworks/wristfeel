use crate::prelude::*;

const MAP_COLUMN_SHIFT: u8 = 8;
const MAP_ROW_SHIFT: u8 = 2;
const MAP_ROW_MASK: u16 = 0xFFC0;
const CELL_COLUMN_SHIFT: u8 = 3;
const CELL_COLUMN_MASK: u16 = 0x001E;
const CELL_ROW_MASK: u16 = 0x01E0;
const BLOCK_ROTATE: u32 = 7;

pub fn level_block_cell_address(cpu: &Cpu) -> Next {
    cpu.sync(0x01429C)?;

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
    if block == 0 {
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        cpu.a[1].set_long(short_address(EMPTY_LEVEL_BLOCK));
        cpu.charge(70 + 28 + 28 + 28 + 28 + 56 + 112);
        return cpu.rts();
    }
    cpu.charge(56);

    cpu.sync(0x0142B2)?;
    if block & 0x80 != 0 {
        cpu.d[0].set_long(0);
        cpu.flags_move(0u32);
        // lea of an absolute short address sign-extends it, so a1 carries the high byte.
        cpu.a[1].set_long(short_address(EMPTY_LEVEL_BLOCK));
        cpu.charge(70 + 28 + 28 + 28 + 28 + 56 + 112);
        return cpu.rts();
    }
    let index = u16::from(block).wrapping_sub(1);
    let block_offset = index.rotate_right(BLOCK_ROTATE);
    let cell_column = x >> CELL_COLUMN_SHIFT & CELL_COLUMN_MASK;
    let cell_row = y.wrapping_add(y) & CELL_ROW_MASK;
    let partial = block_offset.wrapping_add(cell_column);
    let offset = u32::from(partial.wrapping_add(cell_row));
    cpu.d[3].set_word(cell_column);
    cpu.d[4].set_word(cell_row);
    cpu.d[0].set_long(offset);
    cpu.flags_add(partial, cell_row);
    cpu.a[1].set_long(LEVEL_BLOCK_TILES.wrapping_add(short_address(offset)));
    cpu.charge(56 + 28 + 140 + 28 + 28 + 84 + 56 + 28 + 28 + 56 + 28 + 84 + 84 + 112);
    cpu.rts()
}
