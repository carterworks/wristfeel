use crate::prelude::*;

const DEPTH_BAND_SHIFT: u8 = 5;
const PALETTE_INDEX_MASK: u8 = 3;
const PALETTE_BYTES_SHIFT: u8 = 7;
const PALETTE_LONGS: u16 = 32;

pub fn scene_3_palette_by_depth(cpu: &Cpu) -> Next {
    cpu.sync(0x011A9C)?;

    let player_y = player_object_layout::Y.read(PLAYER_OBJECT);
    let surface_y = read_word(GAMEPLAY_SHARED_VALUE.address);
    let depth = player_y.wrapping_sub(surface_y);
    cpu.d[0].set_word(depth);
    cpu.flags_sub(player_y, surface_y);
    if (depth as i16) < 0 {
        cpu.charge(84 + 84 + 70 + 112);
        return cpu.rts();
    }

    let band = depth >> DEPTH_BAND_SHIFT;
    cpu.x.set(depth >> (DEPTH_BAND_SHIFT - 1) & 1 != 0);
    let table_byte = read_byte(SCENE_3_DEPTH_PALETTE_TABLE + u32::from(band));
    let index = table_byte & PALETTE_INDEX_MASK;
    cpu.d[0].set_word(u16::from(index));
    let current = SCENE_3_DEPTH_PALETTE.read();
    cpu.flags_cmp(index, current);
    cpu.charge(84 + 84 + 56 + 42 + 70 + 98 + 56 + 84);
    if index == current {
        cpu.charge(70 + 112);
        return cpu.rts();
    }
    cpu.charge(56);
    cpu.sync(0x011AB6)?;

    SCENE_3_DEPTH_PALETTE.write(index);
    let palette_offset = u16::from(index) << PALETTE_BYTES_SHIFT;
    cpu.d[0].set_word(palette_offset);
    cpu.x.set(false);
    cpu.a[0].set_long(SCENE_3_DEPTH_PALETTES + u32::from(palette_offset));
    cpu.a[1].set_long(short_address(HINT_PALETTE_BUFFER));
    cpu.d[5].set_word(PALETTE_LONGS - 1);
    cpu.flags_move(PALETTE_LONGS - 1);
    cpu.charge(84 + 42 + 98 + 84 + 56 + 56 + 56);

    loop {
        cpu.sync(0x011ACC)?;
        let colours = read_long(cpu.a[0].long());
        cpu.a[0].advance(4);
        write_long(cpu.a[1].long(), colours);
        cpu.a[1].advance(4);
        cpu.flags_move(colours);
        let remaining = cpu.d[5].word().wrapping_sub(1);
        cpu.d[5].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(140 + 98 + 112);
            break;
        }
        cpu.charge(140 + 70);
    }
    cpu.rts()
}
