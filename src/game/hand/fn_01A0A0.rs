use crate::prelude::*;

const TOP_GROUND_SPEED: u16 = 0x0600;

pub fn player_ground_speed_step_by_frame(cpu: &Cpu) -> Next {
    cpu.sync(0x01A0A0)?;

    let player = cpu.a[0].long();
    let timer = object_slot::FRAME_TIMER.read(player);
    cpu.flags_move(timer);
    if timer != 0 {
        cpu.charge(84 + 70 + 112);
        return cpu.rts();
    }

    cpu.d[1].set_long(0);
    let index = u32::from(u16::from(object_slot::FRAME_INDEX.read(player)) * 2);
    cpu.a[1].set_long(PLAYER_GROUND_SPEED_STEP_BY_FRAME_TABLE);
    let step = read_word(PLAYER_GROUND_SPEED_STEP_BY_FRAME_TABLE + index);
    cpu.d[0].set_long(u32::from(step));
    let speed = player_object_layout::GROUND_SPEED.read(player);
    let stepped = speed.wrapping_add(step);
    player_object_layout::GROUND_SPEED.write(player, stepped);
    cpu.flags_add(speed, step);
    cpu.charge(84 + 56 + 28 + 28 + 84 + 28 + 84 + 98 + 112);
    if (stepped as i16) < 0 {
        player_object_layout::GROUND_SPEED.write(player, 0);
        cpu.flags_move(0u16);
        cpu.charge(56 + 112);
    } else {
        cpu.charge(70);
    }

    cpu.sync(0x01A0C6)?;
    let clamped = player_object_layout::GROUND_SPEED.read(player);
    cpu.d[4].set_word(clamped);
    cpu.flags_cmp(clamped, TOP_GROUND_SPEED);
    cpu.charge(84 + 56);
    if clamped < TOP_GROUND_SPEED {
        cpu.charge(70);
    } else {
        player_object_layout::GROUND_SPEED.write(player, TOP_GROUND_SPEED);
        cpu.flags_move(TOP_GROUND_SPEED);
        cpu.charge(56 + 112);
    }
    cpu.charge(112);
    cpu.rts()
}
