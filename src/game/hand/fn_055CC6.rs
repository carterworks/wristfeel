use crate::prelude::*;

const LOWEST: u32 = 0x8000_0000;
const MINUS_ONE: u16 = 0xFFFF;

fn scale_difference(cpu: &Cpu, end: u16, start: u16) -> i64 {
    cpu.d[2].set_word(start);
    let difference = end.wrapping_sub(start);
    cpu.flags_sub(end, start);
    let step = cpu.d[4].word();
    let product = i32::from(difference as i16) * i32::from(step as i16);
    cpu.d[1].set_long(product as u32);
    cpu.flags_move(product as u32);
    84 + 84 + 28 + 266 + 7 * muls_extra_cycles(step)
}

fn divide_by_count(cpu: &Cpu, count: u16) -> i64 {
    if count == 0 {
        return 0;
    }
    let dividend = cpu.d[1].long();
    let cycles = divs_cycles(dividend, count);
    if dividend == LOWEST && count == MINUS_ONE {
        cpu.d[1].set_long(0);
        cpu.flags_move(0u16);
    } else {
        let quotient = dividend as i32 / i32::from(count as i16);
        let remainder = dividend as i32 % i32::from(count as i16);
        if quotient == i32::from(quotient as i16) {
            cpu.d[1].set_long(u32::from(quotient as u16) | (remainder as u32) << 16);
            cpu.flags_move(quotient as u16);
        } else {
            cpu.v.set(true);
        }
    }
    cpu.refresh_skip(7 * cycles);
    7 * cycles
}

fn add_start(cpu: &Cpu) -> u8 {
    let (quotient, start) = (cpu.d[1].word(), cpu.d[2].word());
    let value = quotient.wrapping_add(start);
    cpu.d[1].set_word(value);
    cpu.flags_add(quotient, start);
    cpu.flags_move(value as u8);
    value as u8
}

pub fn blend_object_advance(cpu: &Cpu) -> Next {
    cpu.sync(0x055CC6)?;

    let object = cpu.a[0].long();
    cpu.d[3].set_word(blend_object::STEP_COUNT.read(object));
    cpu.d[4].set_word(blend_object::STEP.read(object));
    let (end, start) = (
        blend_object::FIRST_END.read(object),
        blend_object::FIRST_START.read(object),
    );
    let clocks = scale_difference(cpu, end, start);
    cpu.charge(70 + 84 + 84 + clocks);

    cpu.sync(0x055D84)?;
    let count = cpu.d[3].word();
    if count == 0 {
        cpu.divide_by_zero(0x055D84);
    }
    let clocks = divide_by_count(cpu, count);
    cpu.charge(clocks);

    cpu.sync(0x055D86)?;
    blend_object::FIRST_VALUE.write(object, add_start(cpu));
    let (end, start) = (
        blend_object::SECOND_END.read(object),
        blend_object::SECOND_START.read(object),
    );
    let clocks = scale_difference(cpu, end, start);
    cpu.charge(28 + 84 + clocks);

    cpu.sync(0x055D98)?;
    let clocks = divide_by_count(cpu, count);
    cpu.charge(clocks);

    cpu.sync(0x055D9A)?;
    blend_object::SECOND_VALUE.write(object, add_start(cpu));
    let (end, start) = (
        blend_object::THIRD_END.read(object),
        blend_object::THIRD_START.read(object),
    );
    let clocks = scale_difference(cpu, end, start);
    cpu.charge(28 + 84 + clocks);

    cpu.sync(0x055DAC)?;
    let clocks = divide_by_count(cpu, count);
    cpu.charge(clocks);

    cpu.sync(0x055DAE)?;
    blend_object::THIRD_VALUE.write(object, add_start(cpu));
    let step = cpu.d[4].word();
    let next_step = step.wrapping_add(1);
    cpu.d[4].set_word(next_step);
    cpu.flags_add(step, 1);
    if next_step as i16 <= count as i16 {
        blend_object::STEP.write(object, next_step);
        cpu.flags_move(next_step);
        cpu.charge(28 + 84 + 28 + 28 + 70 + 84 + 112);
        return cpu.rts();
    }
    blend_object::ACTIVE.write(object, 0);
    cpu.flags_move(0u8);
    cpu.charge(28 + 84 + 28 + 28 + 56 + 112 + 112);
    cpu.rts()
}
