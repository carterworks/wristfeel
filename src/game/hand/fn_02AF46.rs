use crate::prelude::*;

const MIRRORED: u8 = 0x80;
const LEFT_OF_CAMERA: i8 = -0x30;
const RIGHT_OF_CAMERA: u16 = 0x170;

pub fn routine_5b8_place_by_side(cpu: &Cpu) -> Next {
    cpu.sync(0x02AF46)?;

    let from_right = ROUTINE_5B8_SIDE_CHOICE.read() != 0;
    routine_5b8_object::MIRROR_BIT.write(cpu.a[0].long(), if from_right { 0 } else { MIRRORED });

    let camera = read_word(CAMERA_X.address);
    let offset = if from_right {
        RIGHT_OF_CAMERA
    } else {
        LEFT_OF_CAMERA as u16
    };
    let x = camera.wrapping_add(offset);
    cpu.d[0].set_word(x);
    cpu.flags_add(camera, offset);
    level_object::X.write(cpu.a[0].long(), x);
    cpu.flags_move(x);

    cpu.charge(84);
    if from_right {
        cpu.charge(70);
    } else {
        cpu.charge(56);
    }
    cpu.charge(112 + 84 + 56 + 84 + 112);
    cpu.rts()
}
