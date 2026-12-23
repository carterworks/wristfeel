use crate::prelude::*;

const PIECE_ENTRY_BYTES: u32 = 6;

pub fn text_piece_close(cpu: &Cpu) -> Next {
    cpu.sync(0x005B88)?;

    let size_offset = cpu.d[7].word().wrapping_sub(1).wrapping_mul(2);
    let piece = cpu.a[3].long();
    let piece_count = cpu.d[4].word();
    let next_count = piece_count.wrapping_add(1);

    let size = read_word(TEXT_PIECE_SIZE_TABLE.wrapping_add(sign_extended(size_offset)));
    write_word(piece, size);

    cpu.d[7].set_word(size_offset);
    cpu.a[3].set_long(piece.wrapping_add(PIECE_ENTRY_BYTES));
    cpu.d[4].set_word(next_count);
    cpu.flags_add(piece_count, 1);

    cpu.charge(28 + 28 + 154 + 84 + 28 + 112);
    cpu.rts()
}
