use crate::prelude::*;

const FILLED_MODE: u16 = 8;
const LAST_RECORD: u16 = 9;
const RECORD_BYTES: u32 = 4;

pub fn level_effect_records_init(cpu: &Cpu) -> Next {
    cpu.sync(0x022C74)?;

    LEVEL_EFFECT_RECORD_MODE.write(FILLED_MODE);
    cpu.a[2].set_long(short_address(LEVEL_EFFECT_RECORDS));
    cpu.a[3].set_long(LEVEL_EFFECT_RECORD_BASE_TABLE);
    cpu.d[0].set_long(0);
    cpu.d[1].set_word(LAST_RECORD);
    cpu.flags_move(LAST_RECORD);
    cpu.charge(112 + 56 + 84 + 28 + 56);

    loop {
        cpu.sync(0x022C8A)?;
        let record = cpu.a[2].long();
        level_effect_record::BASE.write(record, read_byte(cpu.a[3].long()));
        cpu.a[3].advance(1);
        level_effect_record::PHASE.write(record, 0);
        write_word(level_effect_record::ORDER_KEY.of(record), 0);
        cpu.a[2].set_long(record.wrapping_add(RECORD_BYTES));
        cpu.flags_move(0u16);
        let remaining = cpu.d[1].word().wrapping_sub(1);
        cpu.d[1].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 56 + 56 + 70);
    }

    cpu.charge(84 + 56 + 56 + 98 + 112);
    cpu.rts()
}
