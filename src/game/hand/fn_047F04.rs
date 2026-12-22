use crate::prelude::*;

const ROW_SHIFT: u8 = 4;

pub fn object_setup_next_from_table(cpu: &Cpu) -> Next {
    cpu.sync(0x047F04)?;

    let object = cpu.a[0].long();
    cpu.a[1].set_long(sign_extended(object_slot::NEXT.read(object)));
    let substate = u32::from(level_object::SUBSTATE.read(object));
    let row_offset = substate << ROW_SHIFT;
    cpu.d[0].set_long(row_offset);
    // X keeps the last bit the lsl.w shifted out, which is zero for a byte index.
    cpu.x.set(false);
    let row = LINKED_OBJECT_SETUP_TABLE + row_offset;
    let child = cpu.a[1].long();

    object_slot::ROUTINE.write(child, linked_object_setup_row::ROUTINE.read(row));
    write_byte(
        object_slot::TIMER_LIMIT.of(child),
        linked_object_setup_row::CHILD_TIMER_LIMIT_HIGH.read(row),
    );
    let x = linked_object_setup_row::X.read(row);
    level_object::X.write(child, x);
    cpu.flags_move(x);
    cpu.charge(84 + 28 + 84 + 42 + 56 + 126 + 154 + 154);

    cpu.sync(0x047F20)?;
    level_object::Y.write(child, linked_object_setup_row::Y.read(row));
    write_long(
        object_slot::FACING.of(child),
        linked_object_setup_row::CHILD_FACING_LONG.read(row),
    );
    let last = linked_object_setup_row::CHILD_STATE_SCRATCH_LONG.read(row);
    write_long(object_slot::STATE_SCRATCH.of(child), last);
    cpu.flags_move(last);
    cpu.charge(154 + 210 + 210 + 112);
    cpu.rts()
}
