use crate::prelude::*;

const CALL_OPERAND_BYTES: u32 = 2;
const STACK_ENTRY_BYTES: u8 = 4;

pub fn sound_channel_return_from_subroutine(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9D3E)?;

    let channel = cpu.a[5].long();
    let stack_top = sound_channel::STACK_POINTER.read(channel);
    let return_point = read_long(channel.wrapping_add(u32::from(stack_top)));
    let popped = stack_top.wrapping_add(STACK_ENTRY_BYTES);
    sound_channel::STACK_POINTER.write(channel, popped);

    cpu.a[4].set_long(return_point.wrapping_add(CALL_OPERAND_BYTES));
    cpu.d[0].set_long(u32::from(popped));
    cpu.flags_add(stack_top, STACK_ENTRY_BYTES);
    cpu.flags_move(popped);

    cpu.charge(70 + 28 + 84 + 126 + 56 + 28 + 84 + 112);
    cpu.rts()
}
