use crate::prelude::*;

const LINE_3: u32 = 3;
const LONGS_BEFORE_SYNC: i64 = 3;
const LONGS_AFTER_SYNC: i64 = 5;

fn copy_longs(cpu: &Cpu, count: i64) {
    for _ in 0..count {
        let colours = read_long(cpu.a[1].long());
        write_long(cpu.a[2].long(), colours);
        cpu.a[1].advance(4);
        cpu.a[2].advance(4);
        cpu.flags_move(colours);
    }
    cpu.charge(count * 140);
}

pub fn hint_palette_line3_load_for_area(cpu: &Cpu) -> Next {
    cpu.sync(0x011B88)?;

    cpu.a[1].set_long(HINT_PALETTE_LINE3_TABLE);
    let area = PLAYER_AREA_INDEX.read();
    let signed_area = sign_extended(area);
    let choice = read_byte(HINT_PALETTE_LINE3_CHOICE_BY_AREA_TABLE.wrapping_add(signed_area));
    cpu.d[0].set_word(area & 0xFF00 | u16::from(choice));
    cpu.flags_move(choice);
    cpu.charge(84 + 84 + 98);
    if choice != 0 {
        cpu.a[1].advance(PALETTE_LINE_LAYOUT_SIZE);
        cpu.charge(56 + 84);
    } else {
        cpu.charge(70);
    }
    // lea of an absolute short address sign-extends it, so a2 carries the high byte.
    cpu.a[2].set_long(short_address(
        HINT_PALETTE_BUFFER + LINE_3 * PALETTE_LINE_LAYOUT_SIZE,
    ));
    cpu.charge(56);
    copy_longs(cpu, LONGS_BEFORE_SYNC);

    cpu.sync(0x011BA6)?;
    copy_longs(cpu, LONGS_AFTER_SYNC);
    cpu.charge(112);
    cpu.rts()
}
