use crate::prelude::*;

pub fn camera_advance(cpu: &Cpu) -> Next {
    cpu.sync(0x0070C4)?;

    let camera = cpu.a[1].long();
    let x = camera_block::X.read(camera);
    cpu.d[0].set_long(x);
    if (x as i32) < 0 {
        cpu.d[0].set_long(0);
        cpu.charge(112 + 56 + 28);
    } else {
        cpu.charge(112 + 70);
    }
    cpu.flags_move(cpu.d[0].long());

    cpu.sync(0x0070CC)?;
    camera_block::PREVIOUS_X.write(camera, cpu.d[0].long());
    let x = camera_block::X.read(camera);
    let dx = camera_block::DX.read(camera);
    let moved_x = x.wrapping_add(dx);
    cpu.flags_add(x, dx);
    cpu.d[0].set_long(moved_x);
    let min_x = camera_block::MIN_X.read(camera);
    cpu.flags_cmp(moved_x, min_x);
    if (moved_x as i32) < min_x as i32 {
        cpu.d[0].set_long(camera_block::MIN_X.read(camera));
        camera_block::DX.write(camera, 0);
        cpu.flags_move(0u32);
        cpu.charge(112 + 112 + 126 + 126 + 70 + 112 + 168 + 70);
    } else {
        let max_x = camera_block::MAX_X.read(camera);
        cpu.flags_cmp(moved_x, max_x);
        if moved_x as i32 > max_x as i32 {
            cpu.d[0].set_long(camera_block::MAX_X.read(camera));
            camera_block::DX.write(camera, 0);
            cpu.flags_move(0u32);
            cpu.charge(112 + 112 + 126 + 126 + 56 + 126 + 70 + 112 + 168);
        } else {
            cpu.charge(112 + 112 + 126 + 126 + 56 + 126 + 56 + 70);
        }
    }

    cpu.sync(0x007100)?;
    camera_block::X.write(camera, cpu.d[0].long());
    camera_block::PREVIOUS_Y.write(camera, camera_block::Y.read(camera));
    let y = camera_block::Y.read(camera);
    let dy = camera_block::DY.read(camera);
    let moved_y = y.wrapping_add(dy);
    cpu.flags_add(y, dy);
    cpu.d[0].set_long(moved_y);
    let min_y = camera_block::MIN_Y.read(camera);
    cpu.flags_cmp(moved_y, min_y);
    if (moved_y as i32) < min_y as i32 {
        cpu.d[0].set_long(camera_block::MIN_Y.read(camera));
        camera_block::DY.write(camera, 0);
        cpu.flags_move(0u32);
        cpu.charge(112 + 196 + 112 + 126 + 126 + 70 + 112 + 168 + 70);
    } else {
        cpu.charge(112 + 196 + 112 + 126 + 126 + 56);

        cpu.sync(0x007118)?;
        let max_y = camera_block::MAX_Y.read(camera);
        cpu.flags_cmp(moved_y, max_y);
        if moved_y as i32 > max_y as i32 {
            cpu.d[0].set_long(camera_block::MAX_Y.read(camera));
            camera_block::DY.write(camera, 0);
            cpu.flags_move(0u32);
            cpu.charge(126 + 70 + 112 + 168);
        } else {
            cpu.charge(126 + 56 + 70);
        }
    }

    cpu.sync(0x00713A)?;
    camera_block::Y.write(camera, cpu.d[0].long());
    cpu.flags_move(cpu.d[0].long());
    cpu.charge(112 + 112);
    cpu.rts()
}
