use crate::prelude::*;

fn clamp_moved(cpu: &Cpu, moved: u32, delta: u32, lower: u32, upper: u32) -> u32 {
    let min = read_long(lower);
    cpu.flags_cmp(moved, min);
    if (moved as i32) < min as i32 {
        write_long(delta, 0);
        let bound = read_long(lower);
        cpu.flags_move(bound);
        cpu.charge(70 + 168 + 112 + 70);
        return bound;
    }
    let max = read_long(upper);
    cpu.flags_cmp(moved, max);
    if moved as i32 > max as i32 {
        write_long(delta, 0);
        let bound = read_long(upper);
        cpu.flags_move(bound);
        cpu.charge(56 + 126 + 70 + 168 + 112);
        return bound;
    }
    cpu.charge(56 + 126 + 56 + 70);
    moved
}

pub fn camera_advance_keep_previous(cpu: &Cpu) -> Next {
    cpu.sync(0x00A616)?;

    let camera = cpu.a[1].long();
    camera_block::PREVIOUS_X.write(camera, camera_block::X.read(camera));
    let x = camera_block::X.read(camera);
    let dx = camera_block::DX.read(camera);
    let moved_x = x.wrapping_add(dx);
    cpu.flags_add(x, dx);
    cpu.charge(196 + 112 + 126 + 126);
    cpu.d[0].set_long(clamp_moved(
        cpu,
        moved_x,
        camera_block::DX.of(camera),
        camera_block::MIN_X.of(camera),
        camera_block::MAX_X.of(camera),
    ));

    cpu.sync(0x00A64C)?;
    camera_block::X.write(camera, cpu.d[0].long());
    let y = camera_block::Y.read(camera);
    camera_block::PREVIOUS_Y.write(camera, y);
    cpu.d[0].set_long(camera_block::Y.read(camera));
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(112 + 196 + 112);

    cpu.sync(0x00A65A)?;
    let dy = camera_block::DY.read(camera);
    let moved_y = cpu.d[0].long().wrapping_add(dy);
    cpu.flags_add(cpu.d[0].long(), dy);
    cpu.charge(126 + 126);
    cpu.d[0].set_long(clamp_moved(
        cpu,
        moved_y,
        camera_block::DY.of(camera),
        camera_block::MIN_Y.of(camera),
        camera_block::MAX_Y.of(camera),
    ));
    camera_block::Y.write(camera, cpu.d[0].long());
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(112 + 112);
    cpu.rts()
}
