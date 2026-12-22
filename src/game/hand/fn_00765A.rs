use crate::prelude::*;

pub fn nametable_cell_pair_store_last(cpu: &Cpu) -> Next {
    cpu.sync(0x00765A)?;

    let cell_pair = cpu.d[4].long();
    let destination = cpu.a[2].long();
    write_long(destination, cell_pair);
    cpu.a[2].set_long(destination.wrapping_add(4));
    cpu.flags_move(cell_pair);

    cpu.charge(84 + 112);
    cpu.rts()
}
