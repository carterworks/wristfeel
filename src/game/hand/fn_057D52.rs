use crate::prelude::*;

const HIDDEN_FLAG: u8 = 0x02;
const WHITE: u16 = 0x0EEE;

pub fn level_object_hide_unless_palette_white(cpu: &Cpu) -> Next {
    cpu.sync(0x057D52)?;

    let flags_address = object_slot::FLAGS.of(cpu.a[0].long());
    let flags = read_byte(flags_address) & !HIDDEN_FLAG;
    write_byte(flags_address, flags);

    let colour = palette_buffer_layout::LINE0_COLOUR2.read(PALETTE_BUFFER);
    cpu.d[1].set_word(colour);
    cpu.flags_cmp(colour, WHITE);

    if colour == WHITE {
        cpu.charge(140 + 84 + 56 + 70 + 112);
    } else {
        write_byte(flags_address, flags | HIDDEN_FLAG);
        // bset reports the bit bclr has just cleared, so Z ends set.
        cpu.z.set(true);
        cpu.charge(140 + 84 + 56 + 56 + 140 + 112);
    }
    cpu.rts()
}
