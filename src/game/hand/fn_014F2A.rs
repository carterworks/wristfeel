use crate::prelude::*;

const OFFSET_LINES: u16 = 32;
const REPEATED_LINES: u16 = 0xD0;
const REPEAT_PERIOD_LINES: u32 = 16;
const WORK_RAM_BANK: u32 = 0x00FF_0000;

fn charge_dbf(cpu: &Cpu, counter: u32) {
    if counter as u16 != 0xFFFF {
        cpu.charge(70);
    } else {
        cpu.charge(98);
    }
}

pub fn scanline_scroll_fill_offset_lines(cpu: &Cpu) -> Next {
    cpu.sync(0x014F2A)?;

    let offsets_low = scanline_scroll_band::LINE_OFFSETS.read(cpu.a[3].long());
    cpu.d[2].set_long(cpu.d[2].long() & 0xFFFF_0000 | u32::from(offsets_low) | WORK_RAM_BANK);
    cpu.a[4].set_long(cpu.d[2].long());
    cpu.d[7].set_word(OFFSET_LINES - 1);
    cpu.flags_move(OFFSET_LINES - 1);
    cpu.charge(70 + 84 + 112 + 28 + 56);

    let plane_a = cpu.d[6].word();
    for _ in 0..OFFSET_LINES {
        cpu.sync(0x015332)?;
        let offset = read_word(cpu.a[4].long());
        cpu.a[4].advance(2);
        cpu.d[1].set_word(offset);
        let entry = cpu.a[1].long();
        scanline_scroll_entry::PLANE_A.write(entry, plane_a);
        let plane_b = scanline_scroll_entry::PLANE_B.read(entry);
        let moved = plane_b.wrapping_add(offset);
        scanline_scroll_entry::PLANE_B.write(entry, moved);
        cpu.flags_add(plane_b, offset);
        cpu.a[1].advance(SCANLINE_SCROLL_ENTRY_SIZE);
        cpu.d[7].set_word(cpu.d[7].word().wrapping_sub(1));
        cpu.charge(56 + 56 + 84);
        charge_dbf(cpu, cpu.d[7].long());
    }

    cpu.d[7].set_word(REPEATED_LINES - 1);
    cpu.flags_move(REPEATED_LINES - 1);
    cpu.charge(56);
    for _ in 0..REPEATED_LINES {
        cpu.sync(0x015340)?;
        let earlier = cpu.a[1]
            .long()
            .wrapping_sub(REPEAT_PERIOD_LINES * SCANLINE_SCROLL_ENTRY_SIZE);
        let plane_a_copy = scanline_scroll_entry::PLANE_A.read(earlier);
        let plane_b_copy = scanline_scroll_entry::PLANE_B.read(earlier);
        cpu.d[1].set_word(plane_a_copy);
        cpu.d[2].set_word(plane_b_copy);
        scanline_scroll_entry::PLANE_A.write(cpu.a[1].long(), plane_a_copy);
        scanline_scroll_entry::PLANE_B.write(cpu.a[1].long(), plane_b_copy);
        cpu.flags_move(plane_b_copy);
        cpu.a[1].advance(SCANLINE_SCROLL_ENTRY_SIZE);
        cpu.d[7].set_word(cpu.d[7].word().wrapping_sub(1));
        cpu.charge(84 + 84 + 56 + 56);
        charge_dbf(cpu, cpu.d[7].long());
    }
    cpu.charge(112);
    cpu.rts()
}
