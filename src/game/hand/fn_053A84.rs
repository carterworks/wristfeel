use crate::prelude::*;

const RIGHT_MARGIN: u16 = 0x140;
const BOTTOM_MARGIN: u16 = 0xE0;

pub fn object_free_on_return_outside_level_bounds(cpu: &Cpu) -> Next {
    cpu.sync(0x053A84)?;

    let object = cpu.a[0].long();
    cpu.charge(84);
    let mut outside = true;
    let x = level_object::X.read(object);
    cpu.d[0].set_word(x);
    if (x as i16) < 0 {
        cpu.charge(70);
    } else {
        let camera_right = read_word(CAMERA_MAX_X.address);
        let right_limit = camera_right.wrapping_add(RIGHT_MARGIN);
        // X is the carry out of addi.w; the cmp.w that follows leaves it.
        cpu.x
            .set((u32::from(camera_right) + u32::from(RIGHT_MARGIN)) >> 16 != 0);
        cpu.d[1].set_word(right_limit);
        cpu.charge(56 + 84 + 56 + 28);
        if x as i16 > right_limit as i16 {
            cpu.charge(70);
        } else {
            let y = level_object::Y.read(object);
            cpu.d[0].set_word(y);
            cpu.charge(56 + 84);
            if (y as i16) < 0 {
                cpu.charge(70);
            } else {
                let camera_bottom = read_word(CAMERA_MAX_Y.address);
                let bottom_limit = camera_bottom.wrapping_add(BOTTOM_MARGIN);
                cpu.x
                    .set((u32::from(camera_bottom) + u32::from(BOTTOM_MARGIN)) >> 16 != 0);
                cpu.d[1].set_word(bottom_limit);
                cpu.charge(56 + 84 + 56 + 28);
                if (y as i16) < bottom_limit as i16 {
                    outside = false;
                    cpu.flags_cmp(y, bottom_limit);
                    cpu.charge(70);
                } else {
                    cpu.charge(56);
                }
            }
        }
    }

    if outside {
        // Replacing the return address makes the rts below free the object.
        write_long(cpu.a[7].long(), OBJECT_FREE_JUMP_B);
        cpu.flags_move(OBJECT_FREE_JUMP_B);
        cpu.charge(140);
    }
    cpu.charge(112);
    cpu.rts()
}
