use crate::prelude::*;

const PORT1_BIT: u8 = 0x04;

pub fn sound_write_channel_reg(cpu: &Cpu) -> Next {
    cpu.sync(0x0C9980)?;

    let channel_register = sound_channel::CHANNEL_REGISTER.read(cpu.a[5].long());
    let register_number = cpu.d[0].byte();
    if channel_register & PORT1_BIT == 0 {
        let port0_register = register_number.wrapping_add(channel_register);
        cpu.d[0].set_byte(port0_register);
        cpu.flags_add(register_number, channel_register);
        cpu.charge(112 + 56 + 84);
        return cpu.jump(YM2612_WRITE_BANK0, 0x0C9988);
    }
    let channel_offset = channel_register & !PORT1_BIT;
    cpu.d[2].set_long(
        (cpu.d[2].long() & 0xFFFF_FF00 | u32::from(channel_register)) & !u32::from(PORT1_BIT),
    );
    let port1_register = register_number.wrapping_add(channel_offset);
    cpu.d[0].set_byte(port1_register);
    cpu.flags_add(register_number, channel_offset);
    cpu.charge(112 + 70 + 84 + 84 + 28);
    cpu.jump(YM2612_WRITE_BANK1, 0x0C99B0)
}
