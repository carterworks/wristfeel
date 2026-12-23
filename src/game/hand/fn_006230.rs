use crate::prelude::*;

const LAST_WORD_INDEX: u32 = 0x3F;

pub fn palette_restore_masked_words(cpu: &Cpu) -> Next {
    cpu.sync(0x006230)?;

    cpu.d[2].set_long(LAST_WORD_INDEX);
    cpu.a[0].set_long(short_address(HINT_PALETTE_SAVED_COPY));
    cpu.a[1].set_long(short_address(HINT_PALETTE_BUFFER));
    let mask = PALETTE_FADE_MASK;
    cpu.d[0].set_long(read_long(mask));
    let low_mask = mask + 4;
    cpu.d[1].set_long(read_long(low_mask));
    // The long movem moves the refresh deadline; the 140 clocks before it count too.
    cpu.refresh_skip(28 + 56 + 56 + 112);
    cpu.flags_move(LAST_WORD_INDEX);
    cpu.charge(28 + 56 + 56 + 112 + 112);

    loop {
        cpu.sync(0x006240)?;
        // The two roxl.l shift the 64-bit mask d0:d1 left through X, so X carries into d1 and out of d0.
        let (high, low) = (cpu.d[0].long(), cpu.d[1].long());
        let shifted_high = high << 1 | low >> 31;
        cpu.d[1].set_long(cpu.x.shifted_into(low));
        cpu.d[0].set_long(shifted_high);
        let is_selected = high >> 31 != 0;
        cpu.x.set(is_selected);
        if is_selected {
            let word = read_word(cpu.a[0].long());
            write_word(cpu.a[1].long(), word);
            cpu.flags_move(word);
            cpu.charge(56 + 14 + 56 + 14 + 56 + 84 + 70);
        } else {
            cpu.flags_move(shifted_high);
            cpu.charge(56 + 14 + 56 + 14 + 70 + 56 + 56);
        }
        cpu.a[0].advance(2);
        cpu.a[1].advance(2);

        let remaining = cpu.d[2].word().wrapping_sub(1);
        cpu.d[2].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(70);
    }
    cpu.charge(98 + 112);
    cpu.rts()
}
