use crate::prelude::*;

const WAIT_BIT: u8 = 0x01;
const PAL_NUMERATOR: u16 = 5;
const PAL_DENOMINATOR: u16 = 6;

/// Six frames of NTSC last as long as five of PAL.
fn scale_to_pal(cpu: &Cpu) -> i64 {
    let dividend = cpu.d[1].long();
    let cycles = divu_cycles(dividend, PAL_DENOMINATOR);
    let quotient = dividend / u32::from(PAL_DENOMINATOR);
    let remainder = dividend % u32::from(PAL_DENOMINATOR);
    if quotient <= 0xFFFF {
        cpu.d[1].set_long(quotient | remainder << 16);
        cpu.flags_move(quotient as u16);
    } else {
        cpu.v.set(true);
    }
    cpu.refresh_skip(7 * cycles);
    7 * cycles
}

pub fn level_bytecode_op_wait(cpu: &Cpu) -> Next {
    cpu.sync(0x0557F8)?;

    let object = cpu.a[0].long();
    let frames_operand = read_byte(cpu.a[2].long());
    cpu.a[2].advance(1);
    cpu.d[1].set_long(u32::from(frames_operand));
    let wait_flags = script_object::WAIT_FLAGS.read(object);
    script_object::WAIT_FLAGS.write(object, wait_flags | WAIT_BIT);

    if wait_flags & WAIT_BIT == 0 {
        let pal = IS_PAL.read();
        cpu.flags_move(pal);
        if pal == 0 {
            cpu.charge(70 + 28 + 56 + 140 + 56 + 84 + 70);
        } else {
            let scaled = u32::from(PAL_NUMERATOR) * u32::from(frames_operand);
            cpu.d[1].set_long(scaled);
            cpu.flags_move(scaled);
            let extra = mulu_extra_cycles(PAL_NUMERATOR);
            cpu.charge(70 + 28 + 56 + 140 + 56 + 84 + 84 + 294 + 7 * extra);

            cpu.sync(0x055B12)?;
            let clocks = scale_to_pal(cpu);
            cpu.charge(28 + clocks);
        }

        cpu.sync(0x055B16)?;
        script_object::WAIT_FRAMES.write(object, cpu.d[1].word());
        cpu.charge(84);
    } else {
        cpu.charge(70 + 28 + 56 + 140 + 70);
    }

    let frames = script_object::WAIT_FRAMES.read(object);
    let frames_left = frames.wrapping_sub(1);
    script_object::WAIT_FRAMES.write(object, frames_left);
    cpu.flags_sub(frames, 1);
    if frames_left as i16 >= 0 {
        // The cursor is not saved, so the next frame runs this opcode again.
        cpu.push(SCRIPT_OBJECT_UPDATE);
        cpu.charge(112 + 56 + 140 + 112);
        return cpu.rts();
    }
    let waiting = script_object::WAIT_FLAGS.read(object);
    script_object::WAIT_FLAGS.write(object, waiting & !WAIT_BIT);
    // bclr sets Z from the old bit; N, V, C and X stay from the subq.
    cpu.z.set(waiting & WAIT_BIT == 0);
    // Pushing the continuation makes the rts resume the interpreter instead of returning.
    cpu.push(LEVEL_BYTECODE_CONTINUE);
    cpu.charge(112 + 70 + 140 + 140 + 112);
    cpu.rts()
}
