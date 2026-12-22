use crate::prelude::*;

const LAST_RECORD: u16 = 9;
const RECORD_BYTES: u32 = 4;
const RANKED_KEY: u8 = 0xFF;

pub fn level_effect_rank_record_if_lowest(cpu: &Cpu) -> Next {
    cpu.sync(0x022D38)?;

    cpu.a[3].set_long(short_address(LEVEL_EFFECT_RECORDS));
    cpu.d[1].set_word(LAST_RECORD);
    cpu.flags_move(LAST_RECORD);
    cpu.charge(56 + 56);

    let key = cpu.d[0].byte();
    loop {
        cpu.sync(0x022D40)?;
        let other_key = level_effect_record::ORDER_KEY.read(cpu.a[3].long());
        cpu.flags_cmp(key, other_key);
        if (key as i8) < other_key as i8 {
            cpu.charge(84 + 70 + 112);
            return cpu.rts();
        }
        cpu.a[3].advance(RECORD_BYTES);
        let remaining = cpu.d[1].word().wrapping_sub(1);
        cpu.d[1].set_word(remaining);
        if remaining == 0xFFFF {
            break;
        }
        cpu.charge(84 + 56 + 84 + 70);
    }

    let record = cpu.a[2].long();
    let rank = cpu.d[6].byte();
    level_effect_record::ORDER_RANK.write(record, rank);
    let next_rank = rank.wrapping_add(1);
    cpu.d[6].set_byte(next_rank);
    cpu.flags_add(rank, 1);
    level_effect_record::ORDER_KEY.write(record, RANKED_KEY);
    cpu.flags_move(RANKED_KEY);

    cpu.charge(84 + 56 + 84 + 98 + 84 + 28 + 112 + 112);
    cpu.rts()
}
