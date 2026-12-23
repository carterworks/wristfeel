use crate::prelude::*;

const FACTOR_SHIFT: u8 = 8;
const COLUMN_STRIDE: u32 = 4;
const PLANE_B_WORD: u32 = 2;

fn next_band(cpu: &Cpu) -> bool {
    cpu.d[3].set_word(cpu.d[0].word());
    let columns_less_one = vscroll_band_row::COLUMNS_LESS_ONE.read(cpu.a[1].long());
    cpu.d[1].set_word(columns_less_one);
    cpu.flags_move(columns_less_one);
    cpu.a[1].advance(vscroll_band_row::FACTOR.offset);
    columns_less_one as i16 >= 0
}

/// Returns what the multiplication takes besides its fixed cycles.
fn scale_by_band_factor(cpu: &Cpu) -> i64 {
    let row = cpu.a[1]
        .long()
        .wrapping_sub(vscroll_band_row::FACTOR.offset);
    let factor = vscroll_band_row::FACTOR.read(row);
    cpu.a[1].set_long(row.wrapping_add(VSCROLL_BAND_ROW_SIZE));
    cpu.d[2].set_word(factor);
    let product = i32::from(cpu.d[3].word() as i16) * i32::from(factor as i16);
    let scroll = (product >> FACTOR_SHIFT) as u32;
    cpu.d[3].set_long(scroll);
    cpu.n.set(scroll >> 31 != 0);
    cpu.z.set(scroll == 0);
    cpu.v.set(false);
    let is_carried = product as u32 >> (FACTOR_SHIFT - 1) & 1 != 0;
    cpu.x.set(is_carried);
    cpu.c.set(is_carried);
    muls_extra_cycles(factor)
}

fn store_column(cpu: &Cpu) -> bool {
    let scroll = cpu.d[3].word();
    write_word(cpu.a[0].long(), scroll);
    cpu.flags_move(scroll);
    cpu.a[0].advance(COLUMN_STRIDE);
    let remaining = cpu.d[1].word().wrapping_sub(1);
    cpu.d[1].set_word(remaining);
    remaining != 0xFFFF
}

pub fn column_vscroll_from_camera_y(cpu: &Cpu) -> Next {
    cpu.sync(0x00B6C6)?;
    let camera = read_word(CAMERA_Y.address);
    cpu.d[0].set_word(camera);
    cpu.flags_move(camera);
    cpu.a[0].set_long(short_address(COLUMN_VSCROLL_TABLE));
    cpu.a[1].set_long(PLANE_A_VSCROLL_BAND_TABLE);
    cpu.charge(84 + 56 + 84);

    loop {
        cpu.sync(0x00B6D4)?;
        if !next_band(cpu) {
            cpu.charge(28 + 56 + 70);
            break;
        }
        let multiply = scale_by_band_factor(cpu);
        cpu.charge(28 + 56 + 56 + 56 + 266 + 7 * multiply + 56 + 112);
        loop {
            cpu.sync(0x00B6E0)?;
            if !store_column(cpu) {
                cpu.charge(56 + 112 + 98 + 70);
                break;
            }
            cpu.charge(56 + 112 + 70);
        }
    }

    cpu.a[0].set_long(short_address(COLUMN_VSCROLL_TABLE + PLANE_B_WORD));
    cpu.a[1].set_long(PLANE_B_VSCROLL_BAND_TABLE);
    cpu.charge(56 + 84);
    loop {
        cpu.sync(0x00B6F8)?;
        if !next_band(cpu) {
            cpu.charge(28 + 56 + 70 + 112);
            return cpu.rts();
        }
        let multiply = scale_by_band_factor(cpu);
        cpu.charge(28 + 56 + 56 + 56 + 266 + 7 * multiply + 56 + 112);
        loop {
            cpu.sync(0x00B704)?;
            if !store_column(cpu) {
                cpu.charge(56 + 112 + 98 + 70);
                break;
            }
            cpu.charge(56 + 112 + 70);
        }
    }
}
