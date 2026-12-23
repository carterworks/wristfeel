use crate::prelude::*;

const NEXT_STATE_STEP: u8 = 4;

pub fn level_object_advance_when_decoder_idle(cpu: &Cpu) -> Next {
    cpu.sync(0x05D3CC)?;

    let object = cpu.a[0].long();
    let decoder_busy = DECOMPRESSOR_SAVE_FLAG.read() != 0;

    if decoder_busy {
        cpu.charge(70 + 84 + 70 + 112 + 112);
    } else {
        let state = read_byte(object_slot::STATE.of(object));
        write_byte(
            object_slot::STATE.of(object),
            state.wrapping_add(NEXT_STATE_STEP),
        );
        cpu.charge(70 + 84 + 56 + 112 + 112 + 112);
    }

    let countdown = object_slot::BLINK_MASK.read(object);
    let decremented = countdown.wrapping_sub(1);
    object_slot::BLINK_MASK.write(object, decremented);
    cpu.flags_sub(countdown, 1);

    cpu.rts()
}
