use crate::prelude::*;

const ALLOC_FRAME_MASK: u16 = 7;
const ALLOC_FRAME: u16 = 7;
const RECORD_COUNT: u16 = 40;
const RECORD_BYTES: u32 = 8;
const RECORD_IN_USE: u8 = 1;
const PARITY_BIT: u8 = 0x02;
const PARITY_MASK: u8 = 0x01;

pub fn sprite_records_alloc(cpu: &Cpu) -> Next {
    cpu.sync(0x05489A)?;

    let frame_phase = FRAME_COUNTER.read() & ALLOC_FRAME_MASK;
    cpu.d[0].set_word(frame_phase);
    cpu.flags_cmp(frame_phase, ALLOC_FRAME);
    if frame_phase != ALLOC_FRAME {
        cpu.charge(84 + 56 + 56 + 70 + 112);
        return cpu.rts();
    }
    cpu.a[0].set_long(short_address(u32::from(SPRITE_RECORD_BUFFER as u16)));
    cpu.d[7].set_word(RECORD_COUNT - 1);
    cpu.flags_move(RECORD_COUNT - 1);
    cpu.charge(84 + 56 + 56 + 56 + 56 + 56);

    loop {
        cpu.sync(0x0548B0)?;

        let record_flags = sprite_record::FLAGS.read(cpu.a[0].long());
        cpu.flags_move(record_flags);
        if record_flags == 0 {
            break;
        }
        cpu.a[0].advance(RECORD_BYTES);
        let records_left = cpu.d[7].word().wrapping_sub(1);
        cpu.d[7].set_word(records_left);
        if records_left == 0xFFFF {
            cpu.charge(56 + 56 + 56 + 98 + 112);
            return cpu.rts();
        }
        cpu.charge(56 + 56 + 56 + 70);
    }

    let record = cpu.a[0].long();
    let parity = SPRITE_RECORD_PARITY.read();
    cpu.charge(56 + 70 + 112 + 84);
    if parity == 0 {
        sprite_record::FLAGS.write(record, RECORD_IN_USE & !PARITY_BIT);
        cpu.charge(56 + 140 + 70);
    } else {
        sprite_record::FLAGS.write(record, RECORD_IN_USE | PARITY_BIT);
        cpu.charge(70 + 140);
    }
    sprite_record::PARITY_COPY.write(record, parity);
    let next_parity = !parity & PARITY_MASK;
    cpu.d[0].set_byte(next_parity);
    SPRITE_RECORD_PARITY.write(next_parity);
    cpu.flags_move(next_parity);
    cpu.charge(84 + 28 + 56 + 84 + 112);
    cpu.rts()
}
