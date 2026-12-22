use crate::prelude::*;

pub fn decompressor_save_context(cpu: &Cpu) -> Next {
    cpu.sync(0x004C24)?;

    let context = DECOMPRESSOR_SAVED_CONTEXT;
    decompressor_context::SR.write(context, cpu.status());
    decompressor_context::PC.write(context, DECOMPRESSOR_RESUME);
    decompressor_context::A0.write(context, cpu.a[0].long());
    decompressor_context::A1.write(context, cpu.a[1].long());
    decompressor_context::A2.write(context, cpu.a[2].long());
    // The movem.l of three registers ends 112 + 168 + 168 clocks in, where the reference's refresh may move on.
    cpu.refresh_skip(112 + 168 + 168);
    DECOMPRESSOR_SAVE_FLAG.write(1);
    cpu.flags_move(1u8);

    cpu.charge(112 + 168 + 84 + 168 + 112 + 112);
    cpu.rts()
}
