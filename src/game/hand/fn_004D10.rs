use crate::prelude::*;

const LOW_14_BITS: u16 = 0x3FFF;
const WRITE_COMMAND_BIT: u16 = 0x4000;

pub fn vdp_address_command(cpu: &Cpu) -> Next {
    cpu.sync(0x004D10)?;

    let address = cpu.d[0].word();
    let first_word = u32::from(address & LOW_14_BITS | WRITE_COMMAND_BIT);
    let second_word = u32::from(address >> 14);
    let command = first_word << 16 | second_word;

    cpu.d[0].set_long(command);
    // X is always clear here: the lsr.w #2 shifts out a bit that is zero.
    cpu.x.set(false);
    cpu.flags_move(command);
    cpu.charge(462);
    cpu.rts()
}
