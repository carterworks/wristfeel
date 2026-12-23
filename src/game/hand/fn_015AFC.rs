use crate::prelude::*;

fn initialize_slot_fields(slot: u32, handler: u16, row: u8, column: u8) {
    level_object::HANDLER.write(slot, handler);
    level_object::SLOT_ROW.write(slot, row);
    level_object::SLOT_COLUMN.write(slot, column);
}

pub fn level_object_spawn_grid(cpu: &Cpu) -> Next {
    cpu.sync(0x015AFC)?;

    let owner = cpu.a[0].word();
    let mut slot = short_address(LEVEL_OBJECT_SLOTS);
    cpu.a[1].set_long(slot);
    initialize_slot_fields(slot, 0x28, 0, 0);
    cpu.flags_move(0u8);
    cpu.charge(56 + 84 + 112 + 112);
    cpu.sync(0x015B10)?;

    level_object::OWNER.write(slot, owner);
    slot = slot.wrapping_add(LEVEL_OBJECT_SIZE);
    cpu.a[1].set_long(slot);
    initialize_slot_fields(slot, 0x28, 1, 0);
    level_object::OWNER.write(slot, owner);
    let mut slot = level_object_slots_layout::UPPER_SLOTS.of(short_address(LEVEL_OBJECT_SLOTS));
    cpu.a[1].set_long(slot);
    initialize_slot_fields(slot, 0x2C, 0, 1);
    level_object::OWNER.write(slot, owner);
    slot = slot.wrapping_add(LEVEL_OBJECT_SIZE);
    cpu.a[1].set_long(slot);
    cpu.flags_move(owner);
    cpu.charge(84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 84 + 56);
    cpu.sync(0x015B48)?;

    initialize_slot_fields(slot, 0x2C, 0, 2);
    cpu.flags_move(2u8);
    cpu.charge(84 + 112 + 112);
    cpu.sync(0x015B58)?;

    level_object::OWNER.write(slot, owner);
    slot = slot.wrapping_add(LEVEL_OBJECT_SIZE);
    cpu.a[1].set_long(slot);
    initialize_slot_fields(slot, 0x2C, 1, 1);
    level_object::OWNER.write(slot, owner);
    slot = slot.wrapping_add(LEVEL_OBJECT_SIZE);
    cpu.a[1].set_long(slot);
    initialize_slot_fields(slot, 0x2C, 1, 2);
    level_object::OWNER.write(slot, owner);
    cpu.flags_move(owner);
    cpu.charge(84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 84 + 112);
    cpu.rts()
}
