use crate::prelude::*;

const LAST_BYTE_VALUE: u16 = 0xFF;
const PIXEL_BITS: u8 = 4;
const PIXEL_MASK: u16 = 0x0F;

pub fn tiles_remap_pixel_colours(cpu: &Cpu) -> Next {
    cpu.sync(0x062186)?;

    let remap_table = cpu.a[3].long();
    cpu.push(remap_table);
    cpu.d[6].set_long(0);
    cpu.d[4].set_word(LAST_BYTE_VALUE);
    cpu.flags_move(LAST_BYTE_VALUE);
    cpu.charge(84 + 28 + 56);

    loop {
        cpu.sync(0x06218E)?;

        let byte_value = cpu.d[6].word();
        let left_pixel = (byte_value & 0xFF) >> PIXEL_BITS;
        let right_pixel = u32::from(byte_value & PIXEL_MASK);
        let left_colour = read_byte(cpu.a[2].long().wrapping_add(u32::from(left_pixel)));
        let right_colour = read_byte(cpu.a[2].long().wrapping_add(right_pixel));
        let remapped = left_colour << PIXEL_BITS | right_colour;
        cpu.d[0].set_byte(remapped);
        cpu.d[5].set_long(right_pixel);
        write_byte(cpu.a[3].long(), remapped);
        cpu.a[3].advance(1);
        let next_value = byte_value.wrapping_add(1);
        cpu.d[6].set_word(next_value);
        cpu.flags_add(byte_value, 1);
        cpu.flags_cmp(next_value, LAST_BYTE_VALUE);
        cpu.charge(28 + 28 + 98 + 98 + 98 + 28 + 56 + 98 + 56 + 28 + 28);
        if next_value as i16 > LAST_BYTE_VALUE as i16 {
            cpu.charge(56 + 84);
            break;
        }
        cpu.charge(70);
    }
    cpu.a[3].set_long(read_long(cpu.a[7].long()));
    cpu.a[7].advance(4);

    loop {
        cpu.sync(0x0621AE)?;

        let pixel_pair = read_byte(cpu.a[1].long());
        cpu.d[5].set_byte(pixel_pair);
        let remapped = read_byte(cpu.a[3].long().wrapping_add(u32::from(pixel_pair)));
        write_byte(cpu.a[1].long(), remapped);
        cpu.a[1].advance(1);
        cpu.flags_move(remapped);
        let remaining = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(remaining);
        if remaining == 0xFFFF {
            cpu.charge(56 + 126 + 98 + 112);
            return cpu.rts();
        }
        cpu.charge(56 + 126 + 70);
    }
}
