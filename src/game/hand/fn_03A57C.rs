use crate::prelude::*;

const EVERY_8_FRAMES_MASK: u16 = 0x0007;
const COLOUR_STEP: u16 = 0x0020;

pub fn palette_saved_last_colour_step_every_8_frames(cpu: &Cpu) -> Next {
    cpu.sync(0x03A57C)?;

    let phase = FRAME_COUNTER.read() & EVERY_8_FRAMES_MASK;
    if phase != 0 {
        cpu.d[0].set_word(phase);
        cpu.flags_move(phase);
        cpu.charge(84 + 56 + 70 + 112);
        return cpu.rts();
    }

    // movea.w: the address is a word, sign-extended into a1.
    let colour_byte = short_address(
        palette_saved_copy_layout::LAST_COLOUR_LOW_BYTE.of(PALETTE_SAVED_COPY) & 0xFFFF,
    );
    cpu.a[1].set_long(colour_byte);
    let colour = u16::from(read_byte(colour_byte));
    let stepped = colour + COLOUR_STEP;
    write_byte(colour_byte, stepped as u8);
    cpu.d[0].set_word(stepped);
    cpu.flags_add(colour, COLOUR_STEP);
    cpu.flags_move(stepped as u8);

    cpu.charge(84 + 56 + 56 + 56 + 56 + 56 + 56 + 112);
    cpu.rts()
}
