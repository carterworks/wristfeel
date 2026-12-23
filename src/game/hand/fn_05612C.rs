use crate::prelude::*;

pub fn scene_install_interrupt_handlers(cpu: &Cpu) -> Next {
    cpu.sync(0x05612C)?;

    let choice_offset = u32::from(u16::from(SCENE_ID.read()) * 2);
    cpu.d[0].set_long(choice_offset);
    let choice = SCENE_INTERRUPT_CHOICE_TABLE + choice_offset;
    cpu.a[2].set_long(choice);

    let hint_offset = scene_interrupt_choice::HINT_OFFSET.read(choice);
    hint_trampoline_layout::TARGET.write(
        HINT_TRAMPOLINE,
        read_long(SCENE_HINT_HANDLER_TABLE + u32::from(hint_offset)),
    );

    let vint_offset = u32::from(scene_interrupt_choice::VINT_OFFSET.read(choice));
    cpu.d[1].set_long(vint_offset);
    let callback = read_long(SCENE_VINT_CALLBACK_TABLE + vint_offset);
    VINT_FRAME_CALLBACK.write(callback);

    cpu.flags_move(callback);
    // X comes from add.w d0,d0 on a byte, which never carries.
    cpu.x.set(false);

    cpu.charge(28 + 84 + 28 + 84 + 28 + 84 + 210 + 84 + 210 + 112);
    cpu.rts()
}
