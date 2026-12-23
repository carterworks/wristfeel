use crate::prelude::*;

const TIMER_RELOAD: u16 = 2;
const LAST_STEP: i16 = 1;
const ROW_LONGS: u32 = 2;
const PALETTE_CHANGED_BIT: u8 = 0x01;

pub fn level_hook_toggle_line0_colours_12_15(cpu: &Cpu) -> Next {
    cpu.sync(0x057404)?;

    let timer = PALETTE_TOGGLE_TIMER.read();
    let remaining = timer.wrapping_sub(1);
    cpu.d[0].set_word(remaining);
    cpu.flags_sub(timer, 1);
    if remaining as i16 >= 0 {
        PALETTE_TOGGLE_TIMER.write(remaining);
        cpu.flags_move(remaining);
        cpu.charge(84 + 28 + 70 + 84 + 112);
        return cpu.rts();
    }
    PALETTE_TOGGLE_TIMER.write(TIMER_RELOAD);
    let step = PALETTE_TOGGLE_STEP.read();
    let mut next_step = step.wrapping_add(1);
    cpu.charge(84 + 28 + 56 + 112 + 84 + 28 + 56);
    if next_step as i16 > LAST_STEP {
        next_step = 0;
        cpu.d[0].set_long(0);
        cpu.charge(56 + 28);
    } else {
        cpu.charge(70);
    }
    PALETTE_TOGGLE_STEP.write(next_step);
    let pointer_offset = next_step.wrapping_mul(4);
    cpu.d[0].set_word(pointer_offset);
    cpu.flags_add(next_step.wrapping_mul(2), next_step.wrapping_mul(2));
    cpu.a[1].set_long(read_long(
        PALETTE_TOGGLE_LINE0_COLOURS_12_15_TABLE.wrapping_add(sign_extended(pointer_offset)),
    ));
    cpu.a[2].set_long(short_address(u32::from(
        (PALETTE_SAVED_COPY as u16)
            .wrapping_add(palette_saved_copy_layout::LINE0_COLOURS_12_13.offset as u16),
    )));
    cpu.d[7].set_long(ROW_LONGS - 1);
    cpu.flags_move(cpu.d[7].long());
    cpu.charge(84 + 28 + 28 + 126 + 56 + 28);

    loop {
        cpu.sync(0x057432)?;

        let colours = read_long(cpu.a[1].long());
        cpu.a[1].advance(4);
        write_long(cpu.a[2].long(), colours);
        cpu.a[2].advance(4);
        cpu.flags_move(colours);
        let longs_left = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(longs_left);
        if longs_left == 0xFFFF {
            break;
        }
        cpu.charge(140 + 70);
    }
    let slot_bits = LEVEL_SCENE_SLOT_BITS.read();
    LEVEL_SCENE_SLOT_BITS.write(slot_bits | PALETTE_CHANGED_BIT);
    cpu.z.set(slot_bits & PALETTE_CHANGED_BIT == 0);
    cpu.charge(140 + 98 + 140 + 112);
    cpu.rts()
}
