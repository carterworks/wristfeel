use crate::prelude::*;

const SLOW_VERTICAL_BIT: u8 = 0x02;
const SLOW_STEP: u16 = 0x28;

fn step_toward_zero(cpu: &Cpu, address: u32, velocity: u16) -> bool {
    if (velocity as i16) < 0 {
        let stepped = velocity.wrapping_add(SLOW_STEP);
        cpu.flags_add(velocity, SLOW_STEP);
        write_word(address, stepped);
        cpu.charge(56 + 140);
        if (stepped as i16) < 0 {
            cpu.charge(70);
            return false;
        }
        write_word(address, 0);
        cpu.charge(56 + 112 + 70);
        return true;
    }
    let stepped = velocity.wrapping_sub(SLOW_STEP);
    cpu.flags_sub(velocity, SLOW_STEP);
    write_word(address, stepped);
    cpu.charge(70 + 140);
    if stepped as i16 >= 0 {
        cpu.charge(70);
        return false;
    }
    write_word(address, 0);
    cpu.charge(56 + 112);
    true
}

pub fn player_velocity_slow_toward_zero(cpu: &Cpu) -> Next {
    cpu.sync(0x01A424)?;

    let player = cpu.a[0].long();
    let vertical = player_object_layout::SLOW_AXIS_FLAGS.read(player) & SLOW_VERTICAL_BIT != 0;
    let address = player.wrapping_add(if vertical {
        object_slot::VELOCITY_Y.offset
    } else {
        object_slot::VELOCITY_X.offset
    });
    cpu.charge(112 + 84);
    if vertical {
        cpu.charge(70);
    } else {
        cpu.charge(56);
    }
    let velocity = read_word(address);
    cpu.flags_move(velocity);
    if velocity == 0 {
        cpu.charge(70);
    } else {
        cpu.charge(56);
        let cleared = step_toward_zero(cpu, address, velocity);
        if cleared {
            cpu.flags_move(0u16);
        }
        if cleared && vertical && velocity as i16 > 0 {
            cpu.charge(112);
            return cpu.rts();
        }
    }
    cpu.charge(112);
    cpu.rts()
}
