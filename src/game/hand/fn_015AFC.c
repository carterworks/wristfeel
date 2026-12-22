#include "m68k.h"
#include "m68k_hand.h"
#include "names.h"

static void initialize_slot_fields(uint32_t slot, uint16_t handler,
                                   uint8_t row, uint8_t column)
{
  level_object_handler_write(slot, handler);
  level_object_slot_row_write(slot, row);
  level_object_slot_column_write(slot, column);
}

void hand_015AFC(struct cpu *c)
{
  SYNC(0x015AFC);

  uint32_t owner = c->a[0] & 0xFFFFu;
  uint32_t slot = (uint32_t)(int32_t)(int16_t)level_object_slots;
  c->a[1] = slot;
  initialize_slot_fields(slot, 0x28, 0, 0);
  m68k_flags_move8(c, 0);
  CHARGE(56 + 84 + 112 + 112);
  SYNC(0x015B10);

  level_object_owner_write(slot, owner);
  slot += level_object_size;
  c->a[1] = slot;
  initialize_slot_fields(slot, 0x28, 1, 0);
  level_object_owner_write(slot, owner);
  slot = (uint32_t)(int32_t)(int16_t)level_object_slots
         + level_object_slots_layout_upper_slots;
  c->a[1] = slot;
  initialize_slot_fields(slot, 0x2C, 0, 1);
  level_object_owner_write(slot, owner);
  slot += level_object_size;
  c->a[1] = slot;
  m68k_flags_move16(c, owner);
  CHARGE(84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 84 + 56);
  SYNC(0x015B48);

  initialize_slot_fields(slot, 0x2C, 0, 2);
  m68k_flags_move8(c, 2);
  CHARGE(84 + 112 + 112);
  SYNC(0x015B58);

  level_object_owner_write(slot, owner);
  slot += level_object_size;
  c->a[1] = slot;
  initialize_slot_fields(slot, 0x2C, 1, 1);
  level_object_owner_write(slot, owner);
  slot += level_object_size;
  c->a[1] = slot;
  initialize_slot_fields(slot, 0x2C, 1, 2);
  level_object_owner_write(slot, owner);
  m68k_flags_move16(c, owner);
  CHARGE(84 + 56 + 84 + 112 + 112 + 84 + 56 + 84 + 112 + 112 + 84 + 112);
  m68k_rts(c);
}
