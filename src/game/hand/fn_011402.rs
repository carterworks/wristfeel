use crate::prelude::*;

const STEP_LATCH_BIT: u8 = 0x01;
const PALETTE_LINE_MASK: u16 = 0x6000;
const PALETTE_LINE_3: u16 = 0x6000;
const RECOLOURED_LIST_COUNT: u32 = 6;
const NEXT_STEP: u16 = 1;

fn put_on_palette_line_3(cpu: &Cpu, object: u32) -> u16 {
    let tile_base = object_slot::TILE_BASE.read(object);
    let tile_base = tile_base & !PALETTE_LINE_MASK | PALETTE_LINE_3;
    object_slot::TILE_BASE.write(object, tile_base);
    cpu.d[0].set_word(tile_base);
    cpu.flags_move(tile_base);
    tile_base
}

pub fn scene_2_step_recolour_listed_objects(cpu: &Cpu) -> Next {
    cpu.sync(0x011402)?;

    let latch = read_byte(SCENE_2_WAVE_AMPLITUDE.address);
    write_byte(SCENE_2_WAVE_AMPLITUDE.address, latch | STEP_LATCH_BIT);
    if latch & STEP_LATCH_BIT == 0 {
        cpu.z.set(true);
        cpu.charge(70 + 140 + 70 + 112);
        return cpu.rts();
    }
    SCENE_2_WAVE_AMPLITUDE.write(0);

    cpu.a[1].set_long(short_address(u32::from(
        (OBJECT_LIST_HEADS as u16)
            .wrapping_add(object_list_heads_layout::ROUTINE_B8_LIST.offset as u16),
    )));
    cpu.a[6].set_long(sign_extended(read_word(cpu.a[1].long())));
    put_on_palette_line_3(cpu, cpu.a[6].long());

    cpu.a[1].set_long(short_address(u32::from(
        (OBJECT_LIST_HEADS as u16)
            .wrapping_add(object_list_heads_layout::ROUTINE_BC_LIST.offset as u16),
    )));
    cpu.a[6].set_long(sign_extended(read_word(cpu.a[1].long())));
    cpu.d[7].set_long(RECOLOURED_LIST_COUNT - 1);
    cpu.flags_move(cpu.d[7].long());
    cpu.charge(70 + 140 + 56 + 112 + 56 + 56 + 84 + 56 + 56 + 84 + 56 + 56 + 28);

    loop {
        cpu.sync(0x011446)?;

        put_on_palette_line_3(cpu, cpu.a[6].long());
        cpu.a[6].set_long(sign_extended(object_slot::NEXT.read(cpu.a[6].long())));
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 56 + 56 + 84 + 84 + 70);
    }
    SCENE_2_STEP.write(NEXT_STEP);
    cpu.flags_move(NEXT_STEP);
    cpu.charge(84 + 56 + 56 + 84 + 84 + 98 + 112 + 112);
    cpu.rts()
}
